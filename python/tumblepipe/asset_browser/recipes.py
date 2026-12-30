"""Recipes — node clusters saved into the project, shared by everyone on it.

A recipe is a selection of nodes saved with Houdini's ``saveItemsToFile``
(a ``.cpio``), plus a thumbnail of the network editor and the node layout
for the drag ghost. They used to live in TumbleTrove's Network catalog,
in a personal folder per machine; now they are a third entity type of
the pipeline catalog beside assets and shots, stored **per project** so
a recipe one artist saves is on every teammate's grid after a Refresh::

    <project>/recipes/
      <context>/            # sop, lop, obj, ... (short names from
        <slug>/             #   tumbletrove's CONTEXT_MAP)
          entry.json        # {"kind": "recipe", "meta": {...}}
          recipe.cpio       # payload — loaded via loadItemsFromFile
          thumbnail.png     # optional

``entry.json`` keeps the shape the Network catalog wrote, so an old
personal ``<ctx>/recipe/<slug>/`` directory copies in unchanged (the
``recipe`` kind level goes; there is only one kind here).

Recipe ids are ``recipe:<project>:<context>/<slug>``, the same
``<kind>:<project>:<path>`` shape the Multi / Root container ids use, so
the catalog can route them before any of its entity resolvers see them
(``PROJECT/second/third`` parsing would read one as a shot).

A library (``libraries.py``) holds recipes the same way under
``<library>/recipes/``; its recipes' owner segment is ``@<library>``
(``recipe:@Studio:sop/scatter``), they are tagged ``library:<name>``
instead of ``project:<name>``, and Share to Library / Copy to Project
(:meth:`RecipeManager.copy_entry`) move them between the two.

Threading, as for the rest of the catalog: :meth:`RecipeManager.scan_all`
walks the project share and runs on the worker (``warm_up_worker_thread``
/ ``get_assets``) or synchronously after a local write; sidebar counts
read the cache only. ``hou`` and Qt are imported inside the methods that
need them so this module imports headlessly for the property tests.
"""

from __future__ import annotations

import json
import logging
import os
import re
import shutil
import tempfile
from dataclasses import dataclass, field
from datetime import datetime, timezone
from pathlib import Path
from typing import TYPE_CHECKING, Any, Callable

from tumbletrove.asset_browser.api.errors import (
    AssetDiscoveryError, CatalogError, DetailBuildError,
)
from tumblepipe.api import get_user_name
from tumblepipe.util import desktop
from tumblepipe.util.io import write_bytes_atomic
from tumbletrove.asset_browser.api.types import (
    Asset,
    AssetAction,
    AssetDetail,
    CreationField,
)

from .libraries import is_library_owner, library_name, owner_tag
from .library_kinds import LibraryKind

if TYPE_CHECKING:
    from .projects import PipelineProjectRegistry
    from .libraries import LibraryIndex
    from .refresh import BrowserRefresh

log = logging.getLogger(__name__)

#: Directory under the project root that holds every recipe.
RECIPES_DIR = "recipes"
ID_PREFIX = "recipe:"
#: How the creation form's Project dropdown names a library.
LIBRARY_CHOICE_PREFIX = "Library: "
TYPE_TAG = "type:recipe"
#: (recipe context, network context) → the node a drop makes to hold the
#: recipe, and the network inside that node it loads into ("" = the node).
_CONTAINERS = {
    ("sop", "obj"): ("geo", ""),
    ("sop", "lop"): ("sopcreate", "sopnet/create"),
}
CREATE_OPTION = "new_recipe"

_ENTRY_FILE = "entry.json"
_COPY_SUFFIXES = (".copying", ".replaced")  # copy_entry staging folders
_CPIO_FILE = "recipe.cpio"
_THUMB_FILE = "thumbnail.png"
_KIND = "recipe"


# ── Ids ──────────────────────────────────────────────────────


@dataclass(frozen=True)
class RecipeRef:
    """The three parts of a recipe id, ``recipe:<project>:<context>/<slug>``."""

    project: str
    context: str
    slug: str

    @property
    def asset_id(self) -> str:
        return f"{ID_PREFIX}{self.project}:{self.context}/{self.slug}"


def parse_id(asset_id: str) -> RecipeRef | None:
    """``recipe:<project>:<context>/<slug>`` → :class:`RecipeRef`, else None.

    Strict on shape: every segment must be non-empty and the path exactly
    ``context/slug``, so a mangled id never resolves to a neighbouring
    directory.
    """
    if not asset_id or not asset_id.startswith(ID_PREFIX):
        return None
    rest = asset_id[len(ID_PREFIX):]
    project, sep, path = rest.partition(":")
    if not sep or not project:
        return None
    context, sep, slug = path.partition("/")
    if not sep or not context or not slug or "/" in slug:
        return None
    return RecipeRef(project, context, slug)


def is_recipe_id(asset_id: str) -> bool:
    return parse_id(asset_id) is not None


# ── On-disk entries ──────────────────────────────────────────


# Windows reserves these as device names. Which ones actually refuse to
# hold a file varies by Windows version, filesystem and — since the root
# is a studio share — by whatever serves the mount, so the whole
# documented set is avoided rather than just the ones that fail locally.
_RESERVED_NAMES = frozenset({
    "con", "prn", "aux", "nul",
    *(f"com{i}" for i in range(10)),
    *(f"lpt{i}" for i in range(10)),
})


def slugify(name: str) -> str:
    """Convert a human name to a filesystem-safe directory name."""
    s = name.strip().lower()
    s = re.sub(r"[^a-z0-9]+", "_", s)
    s = s.strip("_")
    if not s:
        return "entry"
    if s in _RESERVED_NAMES:
        # A recipe called "NUL" or "COM1" otherwise produced a directory
        # Windows will not write into: mkdir appears to succeed, then
        # every write inside it fails with FileNotFoundError, so the save
        # died with nothing on screen but a logged traceback. Suffixing
        # keeps the slug readable and still round-trips through slugify.
        return f"{s}_entry"
    return s


@dataclass
class RecipeEntry:
    """A recipe found on disk: its id parts, directory and ``meta``."""

    ref: RecipeRef
    entry_dir: Path
    meta: dict = field(default_factory=dict)

    @property
    def asset_id(self) -> str:
        return self.ref.asset_id

    @property
    def name(self) -> str:
        return str(self.meta.get("name") or self.ref.slug)

    @property
    def cpio_path(self) -> Path:
        return self.entry_dir / _CPIO_FILE

    @property
    def thumbnail_path(self) -> Path | None:
        thumb_name = self.meta.get("thumbnail", _THUMB_FILE)
        if not thumb_name:
            return None
        p = self.entry_dir / str(thumb_name)
        return p if p.exists() else None

    @property
    def user_tags(self) -> list[str]:
        tags = self.meta.get("tags", [])
        return [str(t) for t in tags] if isinstance(tags, list) else []


def read_entry(entry_dir: Path) -> dict | None:
    """The ``meta`` dict from ``entry.json``; None when there is none.

    No ``entry.json`` is a folder that is not a recipe (yet: a save writes
    it last). One that is there but is not a recipe's raises ValueError —
    a torn or hand-edited file is a fault to show, not a recipe to hide.
    """
    path = entry_dir / _ENTRY_FILE
    if not path.exists():
        return None
    with path.open(encoding="utf-8") as fh:
        doc = json.load(fh)
    if (
        not isinstance(doc, dict)
        or doc.get("kind") != _KIND
        or not isinstance(doc.get("meta"), dict)
    ):
        raise ValueError(f"{path} is not a recipe entry")
    return dict(doc["meta"])


def write_entry(entry_dir: Path, meta: dict) -> None:
    """Write ``entry.json`` atomically (:func:`write_bytes_atomic`)."""
    document = json.dumps({"kind": _KIND, "meta": meta}, indent=2)
    write_bytes_atomic(entry_dir / _ENTRY_FILE, document.encode("utf-8"))


def recipes_root(project_path: str | os.PathLike) -> Path:
    return Path(project_path) / RECIPES_DIR


def scan_project(project: str, project_path: str | os.PathLike) -> list[RecipeEntry]:
    """Every recipe under ``<project_path>/recipes/<context>/<slug>/``.

    ``iterdir`` for a fixed two-level layout — no ``os.walk`` over a
    share. A directory without a readable ``entry.json`` is skipped.
    """
    root = recipes_root(project_path)
    out: list[RecipeEntry] = []
    if not root.is_dir():
        return out
    for ctx_dir in sorted(root.iterdir()):
        if not ctx_dir.is_dir():
            continue
        for slug_dir in sorted(ctx_dir.iterdir()):
            # A copy being made, or the recipe it replaces (copy_entry),
            # is not a recipe, even with its entry.json written.
            if not slug_dir.is_dir() or slug_dir.name.endswith(_COPY_SUFFIXES):
                continue
            meta = read_entry(slug_dir)
            if meta is None:
                continue
            out.append(RecipeEntry(
                ref=RecipeRef(project, ctx_dir.name, slug_dir.name),
                entry_dir=slug_dir,
                meta=meta,
            ))
    return out


# ── Cards ────────────────────────────────────────────────────


def _created_epoch(meta: dict) -> float:
    """``created_date`` (ISO 8601) as epoch seconds, 0.0 when absent.

    Cards carry it as ``latest_update`` so the pipeline's "Latest Update"
    sort and Edited column treat recipes like any other row — a sort key
    must not mix ISO strings with the entities' floats.
    """
    raw = meta.get("created_date", "")
    if not raw:
        return 0.0
    return datetime.fromisoformat(raw).timestamp()


def active_context() -> str:
    """The network editor's current short context, or ``""``.

    Wraps tumbletrove's ``detect_active_context``.
    """
    from tumbletrove.asset_browser.core.context_map import detect_active_context
    return detect_active_context() or ""


def context_label(context: str) -> str:
    from tumbletrove.asset_browser.core.context_map import CONTEXT_LABELS
    return CONTEXT_LABELS.get(context, context.upper())


def fits_context(recipe_ctx: str, network_ctx: str) -> bool:
    """Whether a drop into a *network_ctx* network places the recipe without
    asking: its own context, or one that gets a container for it."""
    return (recipe_ctx == network_ctx
            or (recipe_ctx, network_ctx) in _CONTAINERS)


def card_fields(entry: RecipeEntry, active_ctx: str, catalog_id: str) -> dict:
    """Constructor kwargs shared by the card and the detail."""
    m = entry.meta
    ref = entry.ref
    tags = {
        f"source:{catalog_id}",
        TYPE_TAG,
        owner_tag(ref.project),
        f"context:{ref.context}",
        f"kind:{_KIND}",
    }
    for t in entry.user_tags:
        tags.add(f"tag:{t}")
    thumb = entry.thumbnail_path
    return dict(
        id=entry.asset_id,
        name=entry.name,
        thumbnail_url=str(thumb) if thumb else "",
        tags=frozenset(tags),
        catalog_id=catalog_id,
        kind=_KIND,
        context=ref.context,
        disabled=bool(active_ctx and not fits_context(ref.context, active_ctx)),
        icon=str(m.get("icon", "") or ""),
        has_deck_items=False,
        metadata={
            "project": ref.project,
            "context": ref.context,
            "node_count": str(m.get("node_count", 0)),
            "created_date": str(m.get("created_date", "")),
            "houdini_version": str(m.get("houdini_version", "")),
            "latest_update": _created_epoch(m),
            "last_user": str(m.get("user", "")),
        },
    )


def build_card(entry: RecipeEntry, active_ctx: str, catalog_id: str) -> Asset:
    return Asset(**card_fields(entry, active_ctx, catalog_id))


def build_detail(entry: RecipeEntry, active_ctx: str, catalog_id: str) -> AssetDetail:
    return AssetDetail(
        description=str(entry.meta.get("description") or "(no description)"),
        **card_fields(entry, active_ctx, catalog_id),
    )


def ghost_data(entry: RecipeEntry):
    """The saved node layout as a drag ghost, or None when it is missing.

    A save always writes ``nodes`` and ``connections``.
    """
    from tumbletrove.asset_browser.core.ghost_overlay import (
        GhostConnection, GhostData, GhostNode,
    )
    m = entry.meta
    nodes_data = m["nodes"]
    if not nodes_data:
        return GhostData(nodes=[GhostNode("null", 0.0, 0.0)])
    nodes = [
        GhostNode(n["type"], n["rel_x"], n["rel_y"]) for n in nodes_data
    ]
    conns = [
        GhostConnection(c["src"], c["src_port"], c["dst"], c["dst_port"])
        for c in m["connections"]
    ]
    return GhostData(nodes=nodes, connections=conns)


# ── Houdini capture / materialize ────────────────────────────


def capture_node_layout(nodes: list) -> tuple[list[dict], list[dict]]:
    """Positions relative to the first node, and the wires between them."""
    if not nodes:
        return [], []
    anchor = nodes[0].position()
    path_to_idx = {n.path(): i for i, n in enumerate(nodes)}
    nodes_data = []
    for n in nodes:
        pos = n.position()
        nodes_data.append({
            "type": n.type().name(),
            "rel_x": round(pos[0] - anchor[0], 3),
            "rel_y": round(pos[1] - anchor[1], 3),
        })
    conns_data = []
    for n in nodes:
        dst_idx = path_to_idx[n.path()]
        for in_port in range(len(n.inputs())):
            src = n.input(in_port)
            if src is None:
                continue
            src_path = src.path()
            if src_path not in path_to_idx:
                continue
            src_idx = path_to_idx[src_path]
            out_port = 0
            for oc in src.outputConnections():
                if (
                    oc.inputNode().path() == n.path()
                    and oc.inputIndex() == in_port
                ):
                    out_port = oc.outputIndex()
                    break
            conns_data.append({
                "src": src_idx,
                "src_port": out_port,
                "dst": dst_idx,
                "dst_port": in_port,
            })
    return nodes_data, conns_data


def capture_thumbnail() -> bytes | None:
    """A 400×300 PNG of the network editor framed on the selection.

    GUI thread only (grabs the screen). None when there is no network
    editor to grab — the card then shows the placeholder. A thumbnail
    is never worth failing the recipe over, so any error is None too.
    """
    try:
        return _capture_thumbnail()
    except Exception:
        log.warning("Recipe thumbnail capture failed", exc_info=True)
        return None


def _capture_thumbnail() -> bytes | None:
    import hou
    from PySide6.QtCore import QBuffer, QByteArray, QIODevice, QPoint, QRect, Qt
    from PySide6.QtOpenGLWidgets import QOpenGLWidget
    from PySide6.QtWidgets import QApplication
    editor = None
    for pane_tab in hou.ui.paneTabs():
        if isinstance(pane_tab, hou.NetworkEditor) and pane_tab.isCurrentTab():
            editor = pane_tab
            break
    if editor is None:
        return None
    editor.homeToSelection()
    # hou.NetworkEditor has no qtWindow() (only SceneViewer does): Houdini
    # draws its native panes into one OpenGL widget per window
    # (RE_WindowDrawable). Read that widget's framebuffer, which is right
    # even when another window covers Houdini (a screen grab is not), and
    # crop it to the network area: screenBounds() gives its size, and it
    # fills the pane's width at the pane's bottom, under the tab bar and
    # path bar.
    pane_rect = editor.pane().qtScreenGeometry()
    drawable = None
    for widget in QApplication.allWidgets():
        if (isinstance(widget, QOpenGLWidget) and widget.isVisible()
                and widget.objectName() == 'RE_WindowDrawable'):
            origin = widget.mapToGlobal(QPoint(0, 0))
            if QRect(origin, widget.size()).contains(pane_rect.center()):
                drawable = widget
                break
    if drawable is None:
        return None
    image = drawable.grabFramebuffer()
    ratio = image.devicePixelRatio()
    bounds = editor.screenBounds().size()
    width = min(int(bounds[0] / ratio), pane_rect.width())
    height = min(int(bounds[1] / ratio), pane_rect.height())
    origin = drawable.mapToGlobal(QPoint(0, 0))
    left = pane_rect.x() - origin.x() + (pane_rect.width() - width) // 2
    top = pane_rect.y() - origin.y() + pane_rect.height() - height
    pixmap = image.copy(QRect(
        int(left * ratio), int(top * ratio),
        int(width * ratio), int(height * ratio)))
    if pixmap.isNull():
        return None
    scaled = pixmap.scaled(
        400, 300, Qt.KeepAspectRatio, Qt.SmoothTransformation)
    ba = QByteArray()
    buf = QBuffer(ba)
    buf.open(QIODevice.WriteOnly)
    scaled.save(buf, "PNG")
    return bytes(ba)


def _place_loaded_nodes(new_nodes: list, drop) -> None:
    """Offset the loaded nodes to the drop position, select them all,
    and display/render-flag the last one."""
    import hou

    if not new_nodes:
        return
    if drop.position is not None:
        anchor = new_nodes[0].position()
        offset = drop.position - anchor - hou.Vector2(0.5, 0.0)
        for n in new_nodes:
            n.setPosition(n.position() + offset)
    for i, n in enumerate(new_nodes):
        n.setSelected(True, clear_all_selected=(i == 0))
    # Not every node type carries the flags (a LOP has no render flag, a
    # ROP no display flag), so each is set where the node has it.
    last = new_nodes[-1]
    for flag in ("setDisplayFlag", "setRenderFlag"):
        setter = getattr(last, flag, None)
        if setter is not None:
            setter(True)


def _load_nodes(network, cpio_path: Path) -> list:
    """Load the recipe file into *network*; the nodes it added."""
    import hou

    existing_paths = {n.path() for n in network.children()}
    try:
        network.loadItemsFromFile(str(cpio_path))
    except hou.LoadWarning:
        # The nodes are loaded; the warning is about something inside them
        # (a parameter an asset's definition no longer has).
        log.warning("Recipe %s loaded with warnings", cpio_path, exc_info=True)
    return [n for n in network.children() if n.path() not in existing_paths]


def _load_in_container(entry: RecipeEntry, drop) -> list:
    """Make the node that holds the recipe in the dropped-on network and
    load the recipe inside it; the loaded nodes.

    A SOP Create goes under the stage's shown node, so what the stage
    already shows stays in it.
    """
    import hou

    node_type, inner = _CONTAINERS[(entry.ref.context, drop.context)]
    network = drop.network
    above = network.displayNode() if drop.context == "lop" else None
    container = network.createNode(
        node_type, slugify(entry.name), force_valid_node_name=True)
    try:
        if above is not None:
            container.setInput(0, above)
        holder = container.node(inner) if inner else container
        new_nodes = _load_nodes(holder, entry.cpio_path)
    except Exception:
        container.destroy()
        raise
    # The recipe shows the node it was saved showing. When that node was not
    # part of the recipe, show the one at the end of its chain.
    if new_nodes and not any(n.isDisplayFlagSet() for n in new_nodes):
        ends = [n for n in new_nodes if not n.outputs()] or new_nodes
        shown = min(ends, key=lambda n: n.position()[1])
        shown.setDisplayFlag(True)
        shown.setRenderFlag(True)
    if drop.position is not None:
        container.setPosition(drop.position - hou.Vector2(0.5, 0.0))
    container.setDisplayFlag(True)
    container.setSelected(True, clear_all_selected=True)
    return new_nodes


def materialize(entry: RecipeEntry, drop) -> bool:
    """Load the recipe's nodes into the dropped-on network editor.

    A SOP recipe dropped at object level or on a stage gets a node to live
    in (:data:`_CONTAINERS`); any other context mismatch asks first.

    Returns True whenever the drop was ours to handle (including a
    cancelled context-mismatch prompt or a failed load, which is
    reported), False only for a pane that is not a network editor so the
    browser can show its fallback menu.
    """
    import hou

    if drop.pane_type != "network_editor":
        return False

    cpio_path = entry.cpio_path
    name = entry.name
    if not cpio_path.exists():
        hou.ui.setStatusMessage(
            f"Recipe file not found for: {name}",
            severity=hou.severityType.Error,
        )
        return True

    recipe_ctx = entry.ref.context
    if recipe_ctx and not fits_context(recipe_ctx, drop.context):
        choice = hou.ui.displayMessage(
            f"This recipe was created in {context_label(recipe_ctx)} "
            f"but you're dropping into {context_label(drop.context)}.\n"
            f"Continue?",
            buttons=("Load Anyway", "Cancel"),
            title="Context Mismatch",
        )
        if choice != 0:
            return True

    # A failure raises into the browser, which reports it and does not
    # retry the drop its own way (TumbleTrove >= 0.48).
    with hou.undos.group(f"Load recipe: {name}"):
        if (recipe_ctx, drop.context) in _CONTAINERS:
            new_nodes = _load_in_container(entry, drop)
        else:
            new_nodes = _load_nodes(drop.network, cpio_path)
            _place_loaded_nodes(new_nodes, drop)

    hou.ui.setStatusMessage(
        f"Loaded recipe: {name} ({len(new_nodes)} nodes)",
        severity=hou.severityType.Message,
    )
    return True


# ── Manager ──────────────────────────────────────────────────


class RecipeManager(LibraryKind):
    """Recipe scanning, cards and mutations for :class:`PipelineCatalog`.

    Handed the project registry and the browser refresh, not the catalog.
    """

    kind = _KIND
    id_prefix = ID_PREFIX
    type_tag = TYPE_TAG

    def owns(self, asset_id: str) -> bool:
        return is_recipe_id(asset_id)

    def project_of(self, asset_id: str) -> str | None:
        ref = parse_id(asset_id)
        return None if ref is None else ref.project

    def warm_up(self) -> None:
        # The sidebar's Recipes rows have their counts on first paint
        # rather than after the first grid query.
        self.scan_all()

    def restamp(self, items: list[Asset]) -> list[Asset]:
        return self.restamp_disabled(items)

    def ghost_data(self, asset: Asset):
        return self.get_ghost_data(asset.id)

    def can_delete(self, asset: Asset) -> bool:
        ref = parse_id(asset.id)
        return ref is not None and self._writable(ref.project)

    def __init__(
        self,
        catalog_id: str,
        *,
        registry: "PipelineProjectRegistry",
        refresh: "BrowserRefresh",
        libraries: "LibraryIndex | None" = None,
    ) -> None:
        self._catalog_id = catalog_id
        self._registry = registry
        self._refresh = refresh
        self._libraries = libraries
        # project name → entries. None until the first scan, so the
        # sidebar can tell "not scanned yet" from "no recipes".
        self._cache: dict[str, list[RecipeEntry]] | None = None
        # Set by a Refresh. The entries stay readable until the grid
        # query rescans: Refresh rebuilds the sidebar on the GUI thread
        # *before* that query runs, and dropping the entries here left
        # the Recipes section with no rows and no count after every
        # Refresh (the auto-refresh timer included).
        self._stale = False
        self._errors: list[CatalogError] = []

    # ── Cache ────────────────────────────────────────────

    def invalidate(self) -> None:
        self._stale = True

    def scan_all(self) -> list[RecipeEntry]:
        """Walk every registered project's ``recipes/`` and cache the result.

        Worker thread (``warm_up_worker_thread``, ``get_assets``), or the
        GUI thread right after a local write — a small, local scan.
        """
        before = self._all_counts() if self._cache is not None else None
        cache: dict[str, list[RecipeEntry]] = {}
        errors: list[CatalogError] = []
        for proj in self._registry.all():
            # One project's unreadable share or torn recipe must not hide
            # every other project's recipes: its recipes are left out and
            # the failure rides on the next page's errors.
            try:
                cache[proj.name] = scan_project(proj.name, proj.project_path)
            except Exception as exc:
                log.exception("recipe scan failed for %s", proj.name)
                errors.append(AssetDiscoveryError(
                    self._catalog_id,
                    f"recipes of {proj.name} could not be read: {exc}",
                    cause=exc,
                ))
                cache[proj.name] = []
        for lib in self._library_list(fresh=True):
            try:
                cache[lib.owner] = scan_project(lib.owner, lib.path)
            except Exception as exc:
                log.exception("recipe scan failed for library %s", lib.name)
                errors.append(AssetDiscoveryError(
                    self._catalog_id,
                    f"recipes of library {lib.name} could not be read: {exc}",
                    cause=exc,
                ))
                cache[lib.owner] = []
        self._cache = cache
        self._errors = errors
        self._stale = False
        if before is not None and self._all_counts() != before:
            # The sidebar was built from the previous scan's counts.
            self._refresh.sidebar()
        return self.cached_entries()

    @property
    def errors(self) -> list[CatalogError]:
        """What the last scan could not read, for the page's errors."""
        return list(self._errors)

    # ── Libraries ────────────────────────────────────────

    def _library_list(self, fresh: bool = False) -> list:
        if self._libraries is None:
            return []
        resolved = self._libraries.current() if fresh else self._libraries.cached()
        return list(resolved.libraries)

    def _library(self, owner: str):
        if not is_library_owner(owner):
            return None
        return next((lib for lib in self._library_list()
                     if lib.owner == owner), None)

    def _writable(self, owner: str) -> bool:
        """A project's recipes are writable; a library's unless its
        ``library.json`` says read-only (or it is no longer listed)."""
        if not is_library_owner(owner):
            return True
        lib = self._library(owner)
        return lib is not None and not lib.read_only

    def _owner_root(self, owner: str) -> Path | None:
        """The folder holding *owner*'s ``recipes/``."""
        if is_library_owner(owner):
            lib = self._library(owner)
            return None if lib is None else lib.path
        proj = self._registry.get(owner)
        return None if proj is None else Path(proj.project_path)

    def share_targets(self, entry: RecipeEntry) -> list[tuple[str, str]]:
        """``(owner, label)`` an entry can be copied to: every writable
        library for a project's recipe, every registered project for a
        library's."""
        if is_library_owner(entry.ref.project):
            return [(p.name, p.name) for p in self._registry.all()]
        return [(lib.owner, lib.name) for lib in self._library_list()
                if not lib.read_only]

    def copy_entry(self, entry: RecipeEntry, owner: str) -> RecipeRef:
        """Copy *entry*'s folder to *owner* (a project or ``@library``),
        replacing a recipe of the same context and slug there; the copy's
        ref. Raises ValueError for an unknown or read-only owner."""
        root = self._owner_root(owner)
        if root is None:
            raise ValueError(f"{owner} is not a registered project or library")
        if not self._writable(owner):
            raise ValueError(f"library {library_name(owner)} is read-only")
        dest = recipes_root(root) / entry.ref.context / entry.ref.slug
        if dest.resolve() == entry.entry_dir.resolve():
            raise ValueError(f"{entry.name} is already there")
        meta = read_entry(entry.entry_dir) or dict(entry.meta)
        meta["copied_from"] = entry.asset_id
        staging = dest.with_name(dest.name + _COPY_SUFFIXES[0])
        if staging.exists():
            shutil.rmtree(staging)
        shutil.copytree(entry.entry_dir, staging, ignore=shutil.ignore_patterns(_ENTRY_FILE))
        # Last: entry.json is what makes the folder a recipe.
        write_entry(staging, meta)
        # The recipe being replaced moves aside until the copy is in its
        # place, so a rename that fails (a file held open on the share)
        # leaves it as it was rather than gone.
        aside = dest.with_name(dest.name + _COPY_SUFFIXES[1])
        if aside.exists():
            shutil.rmtree(aside)
        if dest.exists():
            dest.rename(aside)
        try:
            staging.rename(dest)
        except OSError:
            if aside.exists() and not dest.exists():
                aside.rename(dest)
            shutil.rmtree(staging, ignore_errors=True)
            raise
        shutil.rmtree(aside, ignore_errors=True)
        self.scan_all()
        return RecipeRef(owner, entry.ref.context, entry.ref.slug)

    def _all_counts(self) -> dict[str, dict[str, int]]:
        return {p: self.context_counts(p) for p in (self._cache or {})}

    def cached_entries(self) -> list[RecipeEntry]:
        """Entries from the last scan; empty before any scan."""
        if not self._cache:
            return []
        return [e for entries in self._cache.values() for e in entries]

    def entries(self) -> list[RecipeEntry]:
        """Entries, rescanning first if nothing is cached or a Refresh
        marked the cache stale. The sidebar reads :meth:`context_counts`
        instead, which never scans."""
        if self._cache is None or self._stale:
            return self.scan_all()
        return self.cached_entries()

    def find(self, asset_id: str) -> RecipeEntry | None:
        ref = parse_id(asset_id)
        if ref is None:
            return None
        for e in self.entries():
            if e.ref == ref:
                return e
        return None

    def _require(self, asset_id: str) -> RecipeEntry:
        entry = self.find(asset_id)
        if entry is None:
            raise DetailBuildError(
                self._catalog_id, asset_id, "recipe not found",
            )
        return entry

    def contexts(self) -> list[str]:
        return sorted({e.ref.context for e in self.cached_entries()})

    def context_counts(self, project: str) -> dict[str, int]:
        """``{context: count}`` for one project, from the cache only."""
        counts: dict[str, int] = {}
        for e in (self._cache or {}).get(project, []):
            counts[e.ref.context] = counts.get(e.ref.context, 0) + 1
        return counts

    # ── Cards ────────────────────────────────────────────

    def cards(self) -> list[Asset]:
        """A card per recipe, for the catalog's merged item list."""
        active = active_context()
        cid = self._catalog_id
        return [build_card(e, active, cid) for e in self.entries()]

    def restamp_disabled(self, items: list[Asset]) -> list[Asset]:
        """Re-evaluate every recipe card's ``disabled`` against the
        network editor's context *now* — the cards are cached, the
        context is not."""
        import dataclasses
        active = active_context()
        out: list[Asset] = []
        for a in items:
            if a.kind == _KIND:
                disabled = bool(active and not fits_context(a.context, active))
                if disabled != a.disabled:
                    a = dataclasses.replace(a, disabled=disabled)
            out.append(a)
        return out

    def get_asset(self, asset_id: str) -> Asset | None:
        entry = self.find(asset_id)
        if entry is None:
            return None
        return build_card(entry, active_context(), self._catalog_id)

    def get_detail(self, asset_id: str) -> AssetDetail:
        return build_detail(
            self._require(asset_id), active_context(), self._catalog_id,
        )

    def get_thumbnail(self, asset: Asset):
        entry = self.find(asset.id)
        if entry is None:
            return ""
        if asset.icon:
            # A marker, not a pixmap: get_thumbnail runs on the thumbnail
            # worker, where building a QPixmap is undefined behaviour.
            from tumbletrove.asset_browser.core.thumbnail import IconThumbnail
            return IconThumbnail(asset.icon, 128)
        return entry.thumbnail_path or ""

    def get_ghost_data(self, asset_id: str):
        entry = self.find(asset_id)
        return ghost_data(entry) if entry is not None else None

    def on_drop(self, detail, drop) -> bool:
        entry = self.find(detail.id)
        if entry is None:
            return False
        return materialize(entry, drop)

    # ── Actions / edit / delete ───────────────────────────

    def get_actions(self, detail) -> list[AssetAction]:
        actions = [
            AssetAction(
                id="open_recipe_folder", label="Open Folder",
                icon="folder-open",
            ),
        ]
        ref = parse_id(detail.id)
        if ref is not None and self._writable(ref.project):
            actions += [
                AssetAction(id="edit_entity", label="Edit…", icon="settings"),
                AssetAction(
                    id="delete_entity", label="Delete", icon="x",
                    destructive=True,
                ),
            ]
        return actions

    def execute_action(self, action_id: str, detail) -> bool:
        """Run a recipe action; True when *action_id* was one of ours."""
        if action_id == "open_recipe_folder":
            entry = self.find(detail.id)
            if entry is not None:
                desktop.open_in_file_browser(entry.entry_dir)
            return True
        return False

    def get_edit_fields(self, asset_id: str) -> list[CreationField]:
        entry = self.find(asset_id)
        if entry is None:
            return []
        return [
            CreationField(
                key="name", label="Name", field_type="text",
                readonly=True, initial=entry.name, required=False,
            ),
            CreationField(
                key="context", label="Context", field_type="text",
                readonly=True, initial=context_label(entry.ref.context),
                required=False,
            ),
            CreationField(
                key="description", label="Description", field_type="text",
                initial=str(entry.meta.get("description", "")), required=False,
            ),
            CreationField(
                key="tags", label="Tags", field_type="text",
                initial=", ".join(entry.user_tags), required=False,
            ),
        ]

    def edit(self, asset_id: str, fields: dict) -> bool:
        entry = self.find(asset_id)
        if entry is None or not self._writable(entry.ref.project):
            return False
        updates: dict[str, Any] = {}
        if "description" in fields:
            updates["description"] = str(fields["description"]).strip()
        if "tags" in fields:
            updates["tags"] = _split_tags(str(fields["tags"]))
        if not updates:
            return False
        self.mutate_meta(entry, updates)
        return True

    def mutate_meta(self, entry: RecipeEntry, updates: dict) -> None:
        """Read-modify-write ``entry.json`` and the cached entry alike."""
        fresh = read_entry(entry.entry_dir)
        meta = dict(fresh if fresh is not None else entry.meta)
        meta.update(updates)
        write_entry(entry.entry_dir, meta)
        entry.meta = meta

    def delete(self, asset_id: str) -> bool:
        entry = self.find(asset_id)
        if entry is None or not self._writable(entry.ref.project):
            return False
        shutil.rmtree(entry.entry_dir)
        if self._cache is not None:
            entries = self._cache.get(entry.ref.project, [])
            self._cache[entry.ref.project] = [
                e for e in entries if e.ref != entry.ref
            ]
        return True

    # ── Card menu ────────────────────────────────────────

    def asset_folder(self, asset: Asset) -> Path | None:
        """The browser's Open Folder: the recipe's own folder."""
        entry = self.find(asset.id)
        return None if entry is None else entry.entry_dir

    def card_menu_items(
        self, asset: Asset,
    ) -> list[tuple[str, Callable[[], None]]]:
        entry = self.find(asset.id)
        if entry is None:
            return []
        asset_id = asset.id
        refresh_card = self._refresh.card

        def _edit_description():
            import hou
            from PySide6.QtWidgets import QInputDialog
            text, ok = QInputDialog.getMultiLineText(
                hou.qt.mainWindow(), "Edit Description",
                f"Description for {entry.name}:",
                str(entry.meta.get("description", "")),
            )
            if ok:
                self.mutate_meta(entry, {"description": text})
                refresh_card(asset_id)

        def _set_icon():
            import hou
            from tumbletrove.common.icon_picker import IconPicker
            picker = IconPicker(hou.qt.mainWindow())
            if not picker.exec():
                return
            icon_id = picker.selected_icon()
            if not icon_id:
                hou.ui.setStatusMessage(
                    "No icon selected", severity=hou.severityType.Warning,
                )
                return
            self.mutate_meta(entry, {"icon": icon_id})
            refresh_card(asset_id)
            hou.ui.setStatusMessage(
                f"Set icon: {icon_id} on {entry.name}",
                severity=hou.severityType.Message,
            )

        def _delete():
            import hou
            choice = hou.ui.displayMessage(
                f"Delete recipe \"{entry.name}\"?\n"
                + ("This removes it from the library for every project "
                   "using it and cannot be undone."
                   if is_library_owner(entry.ref.project) else
                   "This removes it from the project for everyone and "
                   "cannot be undone."),
                buttons=("Delete", "Cancel"),
                title="Delete Recipe",
            )
            if choice == 0 and self.delete(asset_id):
                self._refresh.grid()

        def _copy_to(owner: str, label: str):
            def _run():
                import hou
                dest_root = self._owner_root(owner)
                dest = (None if dest_root is None else
                        recipes_root(dest_root) / entry.ref.context / entry.ref.slug)
                if dest is not None and dest.exists():
                    choice = hou.ui.displayMessage(
                        f"{label} already has a recipe \"{entry.ref.slug}\" in "
                        f"{context_label(entry.ref.context)}.\nReplace it?",
                        buttons=("Replace", "Cancel"),
                        title="Recipe Exists",
                    )
                    if choice != 0:
                        return
                ref = self.copy_entry(entry, owner)
                self._refresh.grid()
                hou.ui.setStatusMessage(
                    f"Copied recipe {entry.name} to {label}",
                    severity=hou.severityType.Message,
                )
                return ref
            return _run

        in_library = is_library_owner(entry.ref.project)
        verb = "Copy to Project" if in_library else "Share to Library"
        copies = [
            (f"{verb}: {label}", _copy_to(owner, label))
            for owner, label in self.share_targets(entry)
        ]
        items = []
        if self._writable(entry.ref.project):
            items += [
                ("Edit Description…", _edit_description),
                ("Set Icon…", _set_icon),
            ]
        items += copies
        if self._writable(entry.ref.project):
            items.append(("Delete Recipe", _delete))
        return items

    # ── Creation ─────────────────────────────────────────

    def library_choice(self, name: str) -> str:
        """The creation form's Project dropdown entry for a library."""
        return f"{LIBRARY_CHOICE_PREFIX}{name}"

    def create_target(self, choice: str):
        """A library the creation form's Project dropdown named, as the
        ``name`` / ``project_path`` pair :meth:`create` writes to; None
        when *choice* names no writable library (a project, or nothing)."""
        if not choice.startswith(LIBRARY_CHOICE_PREFIX):
            return None
        name = choice[len(LIBRARY_CHOICE_PREFIX):]
        lib = next((lib for lib in self._library_list()
                    if lib.name == name and not lib.read_only), None)
        if lib is None:
            return None
        from types import SimpleNamespace
        return SimpleNamespace(name=lib.owner, project_path=str(lib.path),
                               label=f"library {lib.name}")

    def creation_fields(
        self, default_project: str, projects: list[str],
        default_library: str = "",
    ) -> list[CreationField]:
        fields = [
            CreationField("name", "Name", required=True),
            CreationField(
                "description", "Description", field_type="text",
                required=False,
            ),
            CreationField(
                "tags", "Tags", field_type="text", required=False,
                default="",
            ),
        ]
        # Writable libraries are offered beside the projects: a recipe
        # saved there is on every project that lists the library.
        choices = list(projects) + [
            self.library_choice(lib.name) for lib in self._library_list()
            if not lib.read_only
        ]
        if len(choices) > 1:
            default = default_project
            if default_library and self.library_choice(default_library) in choices:
                default = self.library_choice(default_library)
            fields.append(CreationField(
                "project", "Save to" if len(choices) > len(projects) else "Project",
                field_type="dropdown",
                choices=tuple(choices),
                default=default,
            ))
        return fields

    def create(self, project, fields: dict) -> str | None:
        """Save the selected nodes as a recipe of *project*.

        GUI thread, straight after the creation dialog. Returns the new
        recipe's id (the browser selects its card) or None when the
        user cancelled or nothing was selected (both said through
        ``hou.ui``). A save that fails raises; ``create_entity`` reports it.
        """
        import hou

        selected = hou.selectedNodes()
        if not selected:
            hou.ui.displayMessage(
                "Select one or more nodes in the network editor "
                "before saving a recipe.",
                title="No Selection",
                severity=hou.severityType.Warning,
            )
            return None

        name = str(fields.get("name", "")).strip()
        if not name:
            hou.ui.displayMessage(
                "Recipe name is required.",
                title="Missing Name",
                severity=hou.severityType.Warning,
            )
            return None
        description = str(fields.get("description", "")).strip()
        tags = _split_tags(str(fields.get("tags", "")))

        # hou.selectedNodes() spans every network, and a selection left
        # behind in another one (/obj while working in /stage) made
        # saveItemsToFile refuse the lot: "Failed to save selected
        # nodes." Keep the network of the most recently selected node.
        parent = selected[-1].parent()
        selected = [n for n in selected if n.parent() == parent]
        cat = parent.childTypeCategory()
        context = _short_context(cat.name()) if cat else "sop"

        root = recipes_root(project.project_path)
        slug = slugify(name)
        entry_dir = root / context / slug
        if entry_dir.exists():
            choice = hou.ui.displayMessage(
                f"A recipe named \"{slug}\" already exists in "
                f"{context_label(context)} for "
                f"{getattr(project, 'label', project.name)}.\nOverwrite?",
                buttons=("Overwrite", "Cancel"),
                title="Recipe Exists",
            )
            if choice != 0:
                return None

        with tempfile.NamedTemporaryFile(suffix=".cpio", delete=False) as tmp:
            tmp_path = Path(tmp.name)
        try:
            parent.saveItemsToFile(selected, str(tmp_path))
            cpio_bytes = tmp_path.read_bytes()
        finally:
            tmp_path.unlink(missing_ok=True)

        thumb_bytes = capture_thumbnail()
        nodes_data, conns_data = capture_node_layout(list(selected))
        hou_ver = ".".join(str(x) for x in hou.applicationVersion())

        meta = {
            "name": name,
            "description": description,
            "tags": tags,
            "node_count": len(selected),
            "created_date": datetime.now(timezone.utc).isoformat(),
            "houdini_version": hou_ver,
            "user": get_user_name(),
            "nodes": nodes_data,
            "connections": conns_data,
            "thumbnail": _THUMB_FILE if thumb_bytes else "",
        }
        entry_dir.mkdir(parents=True, exist_ok=True)
        (entry_dir / _CPIO_FILE).write_bytes(cpio_bytes)
        if thumb_bytes:
            (entry_dir / _THUMB_FILE).write_bytes(thumb_bytes)
        # Last: entry.json is what makes the folder a recipe.
        write_entry(entry_dir, meta)

        # Local write, so a synchronous rescan is cheap and makes the
        # new card and its sidebar count visible at once.
        self.scan_all()
        ref = RecipeRef(project.name, context, slug)
        hou.ui.setStatusMessage(
            f"Saved recipe: {name} ({len(selected)} nodes)",
            severity=hou.severityType.Message,
        )
        return ref.asset_id


def _split_tags(text: str) -> list[str]:
    return [t.strip() for t in text.split(",") if t.strip()]


def _short_context(category_name: str) -> str:
    from tumbletrove.asset_browser.core.context_map import CONTEXT_MAP
    return CONTEXT_MAP.get(category_name, category_name.lower())
