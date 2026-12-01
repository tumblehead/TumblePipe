"""Mark a region of the screen and get its pixels, like a snipping tool.

:func:`grab_region` freezes every screen (a screenshot each), covers each
with a full-screen overlay showing that screenshot dimmed, and lets the
artist drag a rectangle on any of them: a square by default, a free
rectangle while Shift is held. Releasing the mouse hands the marked pixels
to ``on_grab`` as a ``QImage``; **Esc** or a right-click cancels.

The overlay shows the frozen screenshot rather than being see-through, so
what is marked is exactly what is grabbed, the menu that started the grab
is not in it, and nothing on screen changes while the artist marks.

Main thread only: Qt widgets belong to the GUI thread (see *Qt and threads*
in docs/development.md). The arithmetic (drag to rectangle, logical points
to device pixels) is :mod:`tumblepipe.util.screen_region`.
"""

from __future__ import annotations

import logging
from typing import Callable

from PySide6.QtCore import QPoint, QRect, Qt, QTimer
from PySide6.QtGui import (
    QColor, QCursor, QGuiApplication, QImage, QPainter, QPainterPath, QPen,
    QPixmap,
)
from PySide6.QtWidgets import QWidget

from .screen_region import Rect, drag_rect, is_selection, to_pixels

log = logging.getLogger(__name__)

#: How long to wait before taking the screenshots, so the menu that started
#: the grab has gone from the screen.
GRAB_DELAY_MS = 200

_DIM = QColor(0, 0, 0, 120)
_EDGE = QColor(255, 170, 40)
_HINT = "Drag to mark the thumbnail  ·  Shift: free rectangle  ·  Esc: cancel"


class _Overlay(QWidget):
    """One screen's overlay: its frozen screenshot, dimmed outside the
    marked region."""

    def __init__(self, session: "RegionGrab", geometry: QRect, shot: QPixmap) -> None:
        super().__init__(None)
        self._session = session
        self._shot = shot
        self._anchor: tuple[int, int] | None = None
        self._rect: Rect | None = None
        self.setWindowFlags(
            Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.Tool
        )
        self.setAttribute(Qt.WA_DeleteOnClose)
        self.setCursor(Qt.CrossCursor)
        self.setMouseTracking(True)
        self.setFocusPolicy(Qt.StrongFocus)
        self.setGeometry(geometry)

    # ── What is marked ───────────────────────────────────

    def _bounds(self) -> Rect:
        return Rect(0, 0, self.width(), self.height())

    def marked(self) -> Rect | None:
        """The marked rectangle in this overlay's logical points, or None."""
        return self._rect

    def pixels(self, rect: Rect) -> QImage:
        """The screenshot's pixels under *rect* (logical points)."""
        px = to_pixels(
            rect, self._bounds(), (self._shot.width(), self._shot.height()),
        )
        return self._shot.copy(QRect(px.x, px.y, px.w, px.h)).toImage()

    # ── Events ───────────────────────────────────────────

    @staticmethod
    def _point(event) -> tuple[int, int]:
        pos = event.position().toPoint()
        return (pos.x(), pos.y())

    def _update_rect(self, event) -> None:
        if self._anchor is None:
            return
        square = not (event.modifiers() & Qt.ShiftModifier)
        self._rect = drag_rect(
            self._anchor, self._point(event), self._bounds(), square=square,
        )
        self.update()

    def mousePressEvent(self, event) -> None:  # noqa: N802 (Qt override)
        if event.button() == Qt.RightButton:
            self._session.cancel()
            return
        if event.button() != Qt.LeftButton:
            return
        self._session.focus(self)
        self._anchor = self._point(event)
        self._rect = None
        self.update()

    def mouseMoveEvent(self, event) -> None:  # noqa: N802 (Qt override)
        self._update_rect(event)

    def mouseReleaseEvent(self, event) -> None:  # noqa: N802 (Qt override)
        if event.button() != Qt.LeftButton or self._anchor is None:
            return
        self._update_rect(event)
        self._anchor = None
        rect = self._rect
        if rect is not None and is_selection(rect):
            self._session.finish(self, rect)
        else:
            # A click without a drag: keep waiting.
            self._rect = None
            self.update()

    def keyPressEvent(self, event) -> None:  # noqa: N802 (Qt override)
        if event.key() == Qt.Key_Escape:
            self._session.cancel()
            return
        super().keyPressEvent(event)

    def closeEvent(self, event) -> None:  # noqa: N802 (Qt override)
        self._session.closed(self)
        super().closeEvent(event)

    def paintEvent(self, _event) -> None:  # noqa: N802 (Qt override)
        painter = QPainter(self)
        whole = self.rect()
        painter.drawPixmap(whole, self._shot)
        dim = QPainterPath()
        dim.addRect(whole)
        rect = self._rect
        if rect is not None and rect.w and rect.h:
            hole = QPainterPath()
            hole.addRect(rect.x, rect.y, rect.w, rect.h)
            dim = dim.subtracted(hole)
        painter.fillPath(dim, _DIM)
        if rect is not None and rect.w and rect.h:
            painter.setPen(QPen(_EDGE, 1))
            painter.drawRect(rect.x, rect.y, rect.w - 1, rect.h - 1)
            px = to_pixels(
                rect, self._bounds(), (self._shot.width(), self._shot.height()),
            )
            label = f"{px.w} × {px.h}"
            painter.setPen(Qt.white)
            painter.drawText(QPoint(rect.x + 4, max(14, rect.y - 6)), label)
        else:
            painter.setPen(Qt.white)
            painter.drawText(
                whole.adjusted(0, 24, 0, 0), Qt.AlignHCenter | Qt.AlignTop, _HINT,
            )
        painter.end()


#: Grabs in progress, kept alive here: an overlay nobody refers to would be
#: collected with the session.
_ACTIVE: list["RegionGrab"] = []


class RegionGrab:
    """One region grab: an overlay per screen until the artist marks a
    region (``on_grab(image)``) or cancels (``on_cancel()``)."""

    def __init__(
        self,
        on_grab: Callable[[QImage], None],
        on_cancel: Callable[[], None] | None = None,
    ) -> None:
        self._on_grab = on_grab
        self._on_cancel = on_cancel
        self._overlays: list[_Overlay] = []
        self._done = False

    @property
    def overlays(self) -> list[_Overlay]:
        return list(self._overlays)

    def start(self, shots: list[tuple[QRect, QPixmap]] | None = None) -> None:
        """Cover the screens. *shots* is ``(geometry, screenshot)`` per
        screen (each screen's own when None, which is how a test hands in a
        picture of its own)."""
        for other in list(_ACTIVE):
            other.cancel()
        if shots is None:
            shots = [
                (screen.geometry(), screen.grabWindow(0))
                for screen in QGuiApplication.screens()
            ]
        shots = [(g, p) for g, p in shots if not p.isNull()]
        if not shots:
            raise RuntimeError("could not take a screenshot to mark a region on")
        _ACTIVE.append(self)
        for geometry, shot in shots:
            overlay = _Overlay(self, geometry, shot)
            self._overlays.append(overlay)
            overlay.show()
        under = QCursor.pos()
        first = next(
            (o for o in self._overlays if o.geometry().contains(under)),
            self._overlays[0],
        )
        self.focus(first)

    def focus(self, overlay: _Overlay) -> None:
        """Give *overlay* the keyboard, so Esc reaches it."""
        overlay.raise_()
        overlay.activateWindow()
        overlay.setFocus()
        for other in self._overlays:
            if other is not overlay:
                other.releaseKeyboard()
        overlay.grabKeyboard()

    def finish(self, overlay: _Overlay, rect: Rect) -> None:
        if self._done:
            return
        image = overlay.pixels(rect)
        self._close()
        self._on_grab(image)

    def cancel(self) -> None:
        if self._done:
            return
        self._close()
        if self._on_cancel is not None:
            self._on_cancel()

    def closed(self, overlay: _Overlay) -> None:
        """An overlay closed (also from outside, say Alt+F4): that ends the
        grab, as Esc does."""
        if overlay in self._overlays:
            self._overlays.remove(overlay)
        if not self._done:
            self.cancel()

    def _close(self) -> None:
        self._done = True
        if self in _ACTIVE:
            _ACTIVE.remove(self)
        overlays, self._overlays = self._overlays, []
        for overlay in overlays:
            overlay.releaseKeyboard()
            overlay.close()


def grab_region(
    on_grab: Callable[[QImage], None],
    on_cancel: Callable[[], None] | None = None,
    *,
    on_error: Callable[[Exception], None] | None = None,
    delay_ms: int = GRAB_DELAY_MS,
) -> None:
    """Let the artist mark a region of the screen; ``on_grab(image)`` gets
    its pixels, ``on_cancel()`` runs on Esc. Returns at once: the overlay
    starts after *delay_ms*, once the menu that asked for it has closed, so
    a failure to start reaches ``on_error(exc)`` (the log without one), not
    the caller. Main thread only."""

    def start() -> None:
        try:
            RegionGrab(on_grab, on_cancel).start()
        except Exception as exc:
            if on_error is None:
                log.exception("region grab could not start")
            else:
                on_error(exc)

    QTimer.singleShot(delay_ms, start)
