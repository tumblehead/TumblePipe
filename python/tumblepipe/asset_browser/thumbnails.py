"""Per-asset thumbnail sidecar management.

Each pipeline asset / shot stores its thumbnail as ``thumbnail.png``
next to ``description.txt`` in the entity's project-share folder.
:class:`ThumbnailManager` resolves that path, serves it to the
browser via :meth:`get_thumbnail`, and provides three write-side
actions, the card menu's **Thumbnail ▸** submenu with :meth:`refresh`:

- :meth:`capture` — flipbook one frame from the active Scene Viewer.
- :meth:`capture_region` — mark a region of the screen, snipping-tool
  style (``util.screen_region_qt``), and save its pixels (TP #129).
- :meth:`select` — open a file picker and copy a chosen image.

Each write action then asks the open browsers to drop the card's cached
thumbnail and re-fetch the detail panel (:meth:`BrowserRefresh.thumbnail`),
which is also all :meth:`refresh` does.
"""

from __future__ import annotations

import logging
from pathlib import Path
from typing import TYPE_CHECKING, Callable

if TYPE_CHECKING:
    from .refresh import BrowserRefresh

log = logging.getLogger(__name__)


class ThumbnailManager:
    """Thumbnail sidecar reader / writer for the Pipeline catalog."""

    def __init__(
        self,
        *,
        entity_dir: Callable[[str], Path | None],
        refresh: "BrowserRefresh",
    ) -> None:
        self._entity_dir = entity_dir
        self._refresh = refresh

    # ── Path resolution ──────────────────────────────────

    def thumbnail_path(self, asset_id: str) -> Path | None:
        """Return the path to ``thumbnail.png`` for an asset/shot, or
        ``None`` for a malformed id.

        Sidecar lives next to ``description.txt`` in the asset/shot
        root directory so it follows the same project share semantics.
        """
        entity_dir = self._entity_dir(asset_id)
        return None if entity_dir is None else entity_dir / "thumbnail.png"

    def get_thumbnail(self, asset):
        """Return the path to the asset's sidecar thumbnail if present.

        An empty string (placeholder icon) when there isn't one yet.
        """
        p = self.thumbnail_path(asset.id)
        if p is not None and p.exists():
            return p
        return ""

    # ── Write actions ────────────────────────────────────
    #
    # Each runs behind a card menu entry, which is its failure boundary
    # (menus.reporting_menu): anything that goes wrong raises. The region
    # grab finishes later, from the overlay, so it reports for itself.

    def select(self, asset_id: str) -> None:
        """Pick an image off disk and write it to the asset's
        ``thumbnail.png`` sidecar."""
        from PySide6.QtWidgets import QFileDialog
        from PySide6.QtGui import QImage
        import hou

        out_path = self.thumbnail_path(asset_id)
        if out_path is None:
            return

        src, _ = QFileDialog.getOpenFileName(
            hou.qt.mainWindow(),
            "Select Thumbnail",
            "",
            "Images (*.png *.jpg *.jpeg *.tif *.tiff *.bmp *.exr)",
        )
        if not src:
            return

        img = QImage(src)
        if img.isNull():
            raise ValueError(f"{src} is not an image Houdini's Qt can read")

        self._write(asset_id, out_path, img, f"Thumbnail set for {asset_id}")

    def refresh(self, asset_id: str) -> None:
        """Drop the card's cached thumbnail and load it again (the browser
        clears its disk and memory copies), for a sidecar changed on disk."""
        self._refresh.thumbnail(asset_id)

    def capture_region(self, asset_id: str) -> None:
        """Let the artist mark a region of the screen, snipping-tool style,
        and save its pixels as the asset's ``thumbnail.png``: a marked
        square at 512 x 512 like :meth:`capture`, a free rectangle (Shift)
        with its long edge 512. Esc cancels and leaves the sidecar alone.

        Returns at once; the overlay opens once the menu has closed, and
        what goes wrong after that is reported under the entry's name."""
        from tumblepipe.pipe.houdini.ui.report import report_failure, reporting
        from tumblepipe.util.screen_region_qt import grab_region

        out_path = self.thumbnail_path(asset_id)
        if out_path is None:
            return
        action = f"Capture Region for {asset_id}"

        def save(image) -> None:
            reporting(action, lambda: self.save_region(asset_id, image))()

        grab_region(save, on_error=lambda exc: report_failure(action, exc))

    def save_region(self, asset_id: str, image) -> None:
        """Save a grabbed screen region (a ``QImage``) as the asset's
        thumbnail, at :func:`~tumblepipe.util.screen_region.thumbnail_size`."""
        from PySide6.QtCore import Qt
        from tumblepipe.util.screen_region import thumbnail_size

        out_path = self.thumbnail_path(asset_id)
        if out_path is None:
            return
        if image.isNull() or image.width() == 0 or image.height() == 0:
            raise ValueError("the marked region holds no pixels")
        width, height = thumbnail_size(image.width(), image.height())
        scaled = image.scaled(
            width, height, Qt.IgnoreAspectRatio, Qt.SmoothTransformation,
        )
        self._write(
            asset_id, out_path, scaled, f"Captured thumbnail for {asset_id}",
        )

    def _write(self, asset_id: str, out_path: Path, img, message: str) -> None:
        """Write *img* as PNG to the sidecar *out_path*, say *message* in
        the status bar and refresh the card."""
        import hou

        out_path.parent.mkdir(parents=True, exist_ok=True)
        if not img.save(str(out_path), "PNG"):
            raise OSError(f"could not write the thumbnail to {out_path}")

        log.info("%s -> %s", message, out_path)
        hou.ui.setStatusMessage(message, severity=hou.severityType.Message)
        self._refresh.thumbnail(asset_id)

    def capture(self, asset_id: str) -> None:
        """Capture the current frame from the active Scene Viewer and
        write it to the asset's ``thumbnail.png`` sidecar."""
        import hou

        out_path = self.thumbnail_path(asset_id)
        if out_path is None:
            return

        sv = self._find_active_scene_viewer()
        if sv is None:
            hou.ui.displayMessage(
                "Capture thumbnail: there is no Scene Viewer to capture.",
                severity=hou.severityType.Warning,
            )
            return

        out_path.parent.mkdir(parents=True, exist_ok=True)
        # Wipe any stale file so the post-capture existence check means
        # this capture wrote it.
        out_path.unlink(missing_ok=True)

        settings = sv.flipbookSettings().stash()
        settings.output(str(out_path))
        settings.outputToMPlay(False)
        cur = int(hou.frame())
        settings.frameRange((cur, cur))
        settings.useResolution(True)
        settings.resolution((512, 512))
        sv.flipbook(sv.curViewport(), settings)

        # Houdini sometimes inserts a frame-number into the output
        # filename even for a single-frame range
        # (e.g. ``thumbnail.0042.png``). If the literal path is
        # missing, glob the parent for any ``thumbnail*.png`` and
        # rename the newest match to the canonical sidecar path.
        if not out_path.exists():
            cands = sorted(
                out_path.parent.glob("thumbnail*.png"),
                key=lambda p: p.stat().st_mtime,
                reverse=True,
            )
            if cands:
                cands[0].replace(out_path)

        if not out_path.exists():
            raise OSError(f"the flipbook wrote nothing to {out_path}")

        log.info("Captured thumbnail for %s -> %s", asset_id, out_path)
        hou.ui.setStatusMessage(
            f"Captured thumbnail for {asset_id}",
            severity=hou.severityType.Message,
        )
        self._refresh.thumbnail(asset_id)

    # ── Scene-Viewer lookup ──────────────────────────────

    @staticmethod
    def _find_active_scene_viewer():
        """Return the currently active ``hou.SceneViewer``, or any
        Scene Viewer if none is currently focused, or ``None``."""
        import hou
        scene_viewers = [
            tab for tab in hou.ui.paneTabs() if isinstance(tab, hou.SceneViewer)
        ]
        for sv in scene_viewers:
            if sv.isCurrentTab():
                return sv
        return scene_viewers[0] if scene_viewers else None
