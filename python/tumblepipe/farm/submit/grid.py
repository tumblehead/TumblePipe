"""The Farm Submit grid's policy: cells, tick states, stale checks and what gets submitted.

Pure — no Qt, no ``hou``, no config or filesystem reads — so all of it is
testable headlessly (``tests/test_farm_grid.py``). The dialog
(``submit_jobs_dialog``) owns the widgets and feeds this plain data; the
status scan (``submit_status``) supplies the per-cell states.

The grid is *steps*, not settings: rows are entities, columns are pipeline
steps (one publish column per department, then Playblast, Render and, for
shots, Comp), and a ticked cell means "do this step for this entity". Settings stay in the
per-entity tri-state form (``submit_settings``).

Publish cells are individual departments. Ticking anim and light on a row
publishes exactly those two, chained in pool order; **Select stale** is the
one-click way to get what the old "publish up to X" form did.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any, Iterable, Mapping, Sequence

from tumblepipe.config.department_off import applied_departments, read_disabled_departments
from tumblepipe.farm.specs import submission
from tumblepipe.farm.submit import settings as resolve
from tumblepipe.farm.submit.review import ReviewRow
from tumblepipe.farm.submit.stale import stale_note
from tumblepipe.pipe import turntable

# ── cell states ───────────────────────────────────────────

NONE = '-'      # nothing to do: no workfile / no frame range
NEVER = 'o'     # never exported / never made
UNCLAIMED = 'u' # only a Multi's workfile, and it has never exported this entity
STALE = 's'     # older than what it is made from
CURRENT = 'k'   # up to date
PENDING = '?'   # status not read yet
OFF = 'x'       # the department is turned off on this entity (#64)

# OFF is neither: the department is not offered for that entity, so its cell
# can never be ticked, and a column of nothing but OFF and NONE is empty.
# UNCLAIMED is tickable (a Multi's first farm publish starts there) but never
# needs work: Select stale and the upstream warnings leave it alone.
TICKABLE = frozenset({NEVER, UNCLAIMED, STALE, CURRENT, PENDING})
NEEDS_WORK = frozenset({NEVER, STALE})

PUBLISH = 'publish'
PLAYBLAST = 'playblast'
RENDER = 'render'
# Re-comp a shot's newest composite workfile on the farm (designs/
# comp-template.md §7). It reads the shot's renders, not its publishes.
COMP = 'comp'
KINDS = (PUBLISH, PLAYBLAST, RENDER, COMP)
# The kinds that compose published departments up to a cut, so can show
# what is published stale (``unpublished_upstream``). Comp is not one: it
# comps the renders on disk, and a stale publish reaches it only through a
# Render ticked beside it, which warns for itself.
PREVIEWS = (PLAYBLAST, RENDER)


@dataclass(frozen=True)
class Column:
    """One step column. ``department`` is set for publish columns only."""
    key: str
    label: str
    kind: str
    department: str | None = None


def publish_key(department: str) -> str:
    return f'{PUBLISH}:{department}'


def columns_for(context: str, publish_departments: Sequence[str]) -> list[Column]:
    """The step columns for ``context``, publish departments in pool order.

    Playblast and Comp are shots-only, as on the farm side (``batch_submit``
    refuses them on an asset). Render is on both: an asset's render is its
    turntable, a ``th::lookdev_studio`` the farm builds around its staged
    build (#53, :data:`ASSET_RENDER_HINT`).
    """
    columns = [
        Column(publish_key(name), name, PUBLISH, name)
        for name in publish_departments
    ]
    if context == 'shots':
        columns.append(Column(PLAYBLAST, 'Playblast', PLAYBLAST))
    if context in ('shots', 'assets'):
        columns.append(Column(RENDER, 'Render', RENDER))
    if context == 'shots':
        columns.append(Column(COMP, 'Comp', COMP))
    return columns


_TURNTABLE = turntable.farm_frames()

#: The settings panel is never narrower than this, in pixels.
FORMS_MIN_WIDTH = 500
#: Room beside the widest section for the panel's own edges.
FORMS_PADDING = 4


def forms_width(section_widths: Iterable[int], scrollbar: int, current: int = 0) -> int:
    """The settings panel's width: the widest section's minimum width plus
    the vertical scroll bar (which takes its room from the sections when the
    panel scrolls), never under :data:`FORMS_MIN_WIDTH`, and never narrower
    than ``current``, so the panel keeps one width as sections come, go and
    collapse instead of jumping.

    The minimums must be the polished ones: measured when the panel is built,
    before the window's stylesheet reaches the fields, Playblast read 493px
    and came out 553px on screen, so 36px of it hid behind a horizontal
    scroll bar.
    """
    widest = max((int(w) for w in section_widths), default=0)
    return max(FORMS_MIN_WIDTH, int(current), widest + max(0, int(scrollbar)) + FORMS_PADDING)


#: What an asset's Render does, shown on the Assets tab.
ASSET_RENDER_HINT = (
    "An asset's Render is its turntable: th::lookdev_studio around the "
    f"asset's staged build, on the studio's frames ({_TURNTABLE.first}-"
    f"{_TURNTABLE.last}, every {_TURNTABLE.step}th), without opening its "
    "lookdev workfile."
)


def publish_state(
    hip_mtime: float | None,
    export_mtime: float | None,
    shared: bool = False,
) -> str:
    """A department's publish cell, from its newest workfile and export.

    Stale when the workfile was saved after the latest export.

    ``shared`` means the workfile is a Multi's, not the entity's own. A
    Multi covers every member for its departments, but its workfile need
    not export them all (HideAndReek's Backgrounds environment exports one
    shot of twenty), so a member it has never exported is UNCLAIMED rather
    than NEVER: nothing says that workfile publishes it. Once it has, the
    member's cell is stale or current like any other.
    """
    if hip_mtime is None:
        return NONE
    if export_mtime is None:
        return UNCLAIMED if shared else NEVER
    return STALE if hip_mtime > export_mtime else CURRENT


def preview_state(
    preview_mtime: float | None,
    upstream_export_mtimes: Iterable[float | None],
    *,
    available: bool = True,
) -> str:
    """A playblast or render cell.

    ``upstream_export_mtimes`` are the latest exports of the departments the
    preview composes (the pool up to its cut). Stale when any of them was
    published after the preview was made. ``available=False`` (no frame
    range) makes the cell untickable.
    """
    if not available:
        return NONE
    if preview_mtime is None:
        return NEVER
    newest = max((m for m in upstream_export_mtimes if m is not None), default=None)
    if newest is not None and newest > preview_mtime:
        return STALE
    return CURRENT


def comp_state(
    has_workfile: bool,
    comp_mtime: float | None,
    render_mtime: float | None,
    scene: bool = False,
) -> str:
    """A shot's Comp cell.

    Nothing to do without a composite workfile (the farm would refuse the
    re-comp), unless the open workfile comps the shot without a
    th::import_render (``scene``, #80: a slap comp in the render scene,
    which comps the Render ticked beside it); otherwise
    :func:`preview_state` with the render as the one upstream: stale when a
    render landed after the newest comp.
    """
    return preview_state(comp_mtime, [render_mtime], available=has_workfile or scene)


def row_states(
    status,
    columns: Sequence[Column],
    properties: dict,
    publish_departments: Sequence[str],
    *,
    cuts: Mapping[str, str | None],
    scene_comp: bool,
    context: str,
) -> dict[str, str]:
    """``{column key: state}`` of one row from its scan ``status``
    (``status.RowStatus``).

    A scan error leaves every cell :data:`PENDING`. A department turned off
    on the entity (#64) is :data:`OFF` on its publish column, and left out of
    what the row's previews compose. ``cuts`` maps :data:`PLAYBLAST` and
    :data:`RENDER` to the row's department cut; a preview without a frame
    range is nothing to do (an asset's turntable renders the studio's
    frames, #53). The Comp cell measures against the render the Render
    column does (its cut's newest version), so a new render shows the comp
    stale; ``scene_comp`` is the open workfile's comp of the shot (#80).
    """
    if status.error:
        return {column.key: PENDING for column in columns}
    has_range = context == 'assets' or (
        resolve.nested(properties, 'frame_start') is not None
        and resolve.nested(properties, 'frame_end') is not None
    )
    off = read_disabled_departments(properties)
    states: dict[str, str] = {}
    for column in columns:
        if column.kind == PUBLISH:
            states[column.key] = OFF if column.department in off else publish_state(
                status.hip_mtimes.get(column.department),
                status.export_mtimes.get(column.department),
                shared=column.department in status.shared,
            )
        elif column.kind == COMP:
            states[column.key] = comp_state(
                status.comp_workfile, status.comp_mtime, status.render_mtime,
                scene=scene_comp,
            )
        else:
            cut = applied_departments(preview_cut(publish_departments, cuts[column.kind]), off)
            preview = (
                status.playblast_mtime if column.kind == PLAYBLAST else status.render_mtime
            )
            states[column.key] = preview_state(
                preview,
                [status.export_mtimes.get(name) for name in cut],
                available=has_range,
            )
    return states


def scene_comp_errors(settings: dict, aovs: Sequence[str]) -> list[str]:
    """Why a row cannot comp the open workfile's comp of its shot, which
    has no th::import_render and reads the Render of the same submit (#80):
    no Render ticked, one without the full range, or channels its Slap
    Comp Imports' ``aovs`` cannot be read from (``pipe.comp.
    scene_comp_problems``). ``settings`` are the row's resolved ones."""
    from tumblepipe.config.channels import read_channel_names
    from tumblepipe.pipe import comp
    render = bool(settings.get('render'))
    return comp.scene_comp_problems(
        render,
        render and settings.get('render_mode') in submission.FULL_RENDER_MODES,
        read_channel_names(settings) if render else [],
        aovs,
    )


# ── ticks ─────────────────────────────────────────────────

CellKey = tuple  # (entity uri string, column key)


def tri_state(keys: Iterable[CellKey], ticks: set) -> str:
    """``'on'`` when every key is ticked, ``'mixed'`` for some, ``'off'`` for none.

    An empty set of keys is ``'off'``: a header over nothing tickable must
    not claim to be checked.
    """
    keys = list(keys)
    count = sum(1 for key in keys if key in ticks)
    if not keys or count == 0:
        return 'off'
    return 'on' if count == len(keys) else 'mixed'


def toggle(keys: Iterable[CellKey], ticks: set) -> set:
    """Tick every key, or clear them all when every one is already ticked.

    The checkbox rule: clicking an empty or partly checked box fills it,
    clicking a full one empties it. Returns a new set.
    """
    keys = list(keys)
    result = set(ticks)
    if keys and all(key in ticks for key in keys):
        result.difference_update(keys)
    else:
        result.update(keys)
    return result


def stale_keys(states: Mapping[CellKey, str]) -> list[CellKey]:
    """Every cell that needs work: stale, or never done."""
    return [key for key, state in states.items() if state in NEEDS_WORK]


def drop_untickable(ticks: set, states: Mapping[CellKey, str]) -> set:
    """Ticks minus any cell whose status arrived as nothing-to-do."""
    return {key for key in ticks if states.get(key, PENDING) in TICKABLE}


# ── per-row submission ────────────────────────────────────

def row_kinds(uri: str, columns: Sequence[Column], ticks: set) -> list[str]:
    """The step kinds ticked on one row, in ``KINDS`` order."""
    ticked = {c.kind for c in columns if (uri, c.key) in ticks}
    return [kind for kind in KINDS if kind in ticked]


def ticked_kinds(columns: Sequence[Column], ticks: set) -> list[str]:
    """The step kinds with at least one ticked cell, in ``KINDS`` order.

    The settings panel shows only these kinds' sections: a Render section
    beside a grid that submits no render is settings for nothing.
    """
    kind_of = {c.key: c.kind for c in columns}
    ticked = {kind_of.get(key) for _uri, key in ticks}
    return [kind for kind in KINDS if kind in ticked]


def opened_ticks(
    uris: Iterable[str],
    columns: Sequence[Column],
    kinds: Sequence[str],
    department: str | None = None,
) -> set:
    """The cells ticked when the grid opens for ``uris``.

    Every ``kinds`` column of each row, except that a ``department`` (the
    open workfile's) narrows the publish columns to that department's: the
    grid opened from an animation workfile means "publish my animation",
    not every department of the shot.
    """
    return {
        (uri, c.key)
        for uri in uris
        for c in columns
        if c.kind in kinds
        and (c.kind != PUBLISH or department is None or c.department == department)
    }


def active_rows(rows: Iterable[str], workfile_entities: Iterable[str]) -> frozenset:
    """The grid rows that are the open workfile's: its entity's row, or,
    for a Multi's workfile, each member's.

    The dialog highlights them (Remy, 2026-11-18: "when you submit a render
    and accidentally disable the task, it's sometimes hard to find the
    entity again"), so the answer depends on the workfile alone, never on
    what is ticked, filtered or was opened: a card's **Submit Jobs…** for
    another shot still marks the shot whose workfile is open. An entity of
    the other context (an asset workfile, on the Shots tab), or one the
    grid does not list, marks nothing.
    """
    wanted = {str(uri) for uri in workfile_entities}
    return frozenset(row for row in rows if row in wanted)


def scroll_target(
    rows: Sequence[str], active: Iterable[str], opened: Iterable[str],
    hidden: Iterable[str] = (),
) -> str | None:
    """The row brought into view when the grid opens: the first row the
    grid was opened for (its ticked rows), else the first of the open
    workfile's rows (:func:`active_rows`), in the grid's order; a hidden
    (filtered-out) row is never the target. None: stay at the top.

    Opened from the workfile (the Render quick action, th::import_render's
    Render) the two are the same rows. They differ for a card's **Submit
    Jobs…** on another entity, where the card's entity is what was asked
    for, and for a workfile that seeds no ticks (opened with nothing
    ticked), where the workfile's row is the only one to go to.
    """
    active, opened, hidden = set(active), set(opened), set(hidden)
    for wanted in (opened, active):
        for row in rows:
            if row in wanted and row not in hidden:
                return row
    return None


#: The tooltip on the open workfile's row.
ACTIVE_ROW_TIP = "The entity of the workfile you have open."


def token_rgba(token: str) -> tuple[int, int, int, int]:
    """A theme colour token as ``(red, green, blue, alpha)``, each 0 to 255.

    TumbleTrove's tokens are ``#rrggbb`` (opaque) or, for a translucent one
    such as ``ACCENT_DIM`` (the selected / highlight wash), the stylesheet
    form ``rgba(r, g, b, a)``, which a painter's colour cannot be built
    from directly. Raises ``ValueError`` on anything else, so a token that
    changes form fails loudly instead of painting black.
    """
    text = str(token).strip()
    if text.startswith('#') and len(text) == 7:
        return (int(text[1:3], 16), int(text[3:5], 16), int(text[5:7], 16), 255)
    if text.lower().startswith('rgba(') and text.endswith(')'):
        parts = [part.strip() for part in text[5:-1].split(',')]
        if len(parts) == 4:
            values = tuple(int(part) for part in parts)
            if all(0 <= value <= 255 for value in values):
                return values
    raise ValueError(f'not a colour token: {token!r}')


def row_publish_departments(uri: str, columns: Sequence[Column], ticks: set) -> list[str]:
    """The ticked publish departments of one row, in pool (column) order."""
    return [
        c.department for c in columns
        if c.kind == PUBLISH and (uri, c.key) in ticks
    ]


def default_preview_department(renderable: Sequence[str]) -> str | None:
    """The Playblast / Render **Up to** for an entity that configures none.

    The *last* renderable department, so an unconfigured preview composes
    the whole shot. The first used to be the default, which on a typical
    pool is layout: a playblast from Farm Submit opened with no workfile
    department to pin (a card's Submit Jobs…, TumbleTrove Desktop's Farm
    Submit) then silently left out animation.
    """
    return renderable[-1] if renderable else None


def preview_department_fallback(renderable: Sequence[str]):
    """The Up to default for one entity: :func:`default_preview_department`
    over the renderable departments *not turned off* on it (#64).

    Returns a callable of the entity's properties, the form
    ``settings.entity_value`` takes for a per-entity fallback. Without it a
    shot whose last renderable department is off defaulted its Render and
    Playblast cut to that department, and Farm Submit then refused the cut.
    """
    from tumblepipe.config.department_off import read_disabled_departments

    names = list(renderable)

    def fallback(properties: dict) -> str | None:
        off = set(read_disabled_departments(properties or {}))
        return default_preview_department([n for n in names if n not in off])

    return fallback


def active_departments(renderable: Sequence[str], properties_list: Sequence[dict]) -> list[str]:
    """What the Up to menus list for a batch: the renderable departments
    (pool order) turned on for *every* entity in it (Remy, 2026-11-20).

    A department turned off on one ticked shot is a cut Farm Submit refuses
    for that shot (#64), so it is not offered while that shot is ticked;
    untick it, or leave the cut on ``⟨per entity⟩``, where each shot takes
    its own latest. An empty batch lists them all.
    """
    off: set = set()
    for properties in properties_list:
        off.update(read_disabled_departments(properties or {}))
    return [name for name in renderable if name not in off]


def department_options(active: Sequence[str], pinned: str | None) -> list[str]:
    """The Up to menu's rows after its placeholder: ``active`` in pool
    order, plus a ``pinned`` choice they no longer hold at the end, so a
    change of ticks never changes the artist's pick behind their back (the
    Warnings column then says the cut is off on that shot)."""
    options = list(active)
    if pinned and pinned not in options:
        options.append(pinned)
    return options


def preview_cut(departments: Sequence[str], cut: str | None) -> list[str]:
    """The pool departments up to and including ``cut`` (all when unknown)."""
    departments = list(departments)
    if cut in departments:
        return departments[:departments.index(cut) + 1]
    return departments


def unpublished_upstream(
    uri: str,
    columns: Sequence[Column],
    ticks: set,
    states: Mapping[CellKey, str],
    *,
    cuts: Mapping[str, str | None],
) -> list[str]:
    """Departments a ticked preview on this row would show stale.

    For each ticked preview (``cuts`` maps its kind to its department cut),
    the publish columns inside the cut that need work and are not ticked.
    The warning, not a block: previewing what is published is sometimes the
    point.
    """
    previews = [
        c for c in columns
        if c.kind in PREVIEWS and (uri, c.key) in ticks
    ]
    if not previews:
        return []
    publish_columns = [c for c in columns if c.kind == PUBLISH]
    names = [c.department for c in publish_columns]
    missing: list[str] = []
    for preview in previews:
        inside = set(preview_cut(names, cuts.get(preview.kind)))
        for column in publish_columns:
            key = (uri, column.key)
            if (
                column.department in inside
                and states.get(key) in NEEDS_WORK
                and key not in ticks
                and column.department not in missing
            ):
                missing.append(column.department)
    return missing


def finish_row_settings(settings: dict, publish_departments: Sequence[str]) -> dict:
    """The resolver's settings for one row, with the grid's publish: the
    ticked departments (``pub_departments``), which ``batch_submit``
    publishes exactly."""
    out = dict(settings)
    if out['publish']:
        out['pub_departments'] = list(publish_departments)
    return out


def submitted_publishes(configs: Sequence[dict]) -> list[tuple[str, str]]:
    """``(entity uri, department)`` of every publish the plan rows
    (``ResolvedRow.job_config``) send, in row and pool order: what the open
    scene's export nodes are told was submitted
    (``pipe.houdini.ui.farm_submit.mark_scene_publishes``)."""
    out = []
    for config in configs:
        settings = config.get('settings') or {}
        if not settings.get('publish'):
            continue
        uri = config['entity']['uri']
        out.extend((uri, name) for name in settings.get('pub_departments') or ())
    return out


def breakdown(
    uris: Sequence[str],
    columns: Sequence[Column],
    ticks: set,
) -> tuple[dict[str, int], dict[str, int], int]:
    """What a submission holds: ``(per kind, per publish department, rows)``.

    Kinds with nothing ticked are left out; publish departments come in
    column (pool) order. The confirmation lists these, one line per kind.
    """
    kinds: dict[str, int] = {}
    departments: dict[str, int] = {}
    rows = 0
    for uri in uris:
        touched = False
        for column in columns:
            if (uri, column.key) not in ticks:
                continue
            touched = True
            kinds[column.kind] = kinds.get(column.kind, 0) + 1
            if column.kind == PUBLISH:
                departments[column.department] = departments.get(column.department, 0) + 1
        rows += touched
    ordered_kinds = {kind: kinds[kind] for kind in KINDS if kind in kinds}
    ordered_departments = {
        c.department: departments[c.department]
        for c in columns if c.kind == PUBLISH and c.department in departments
    }
    return ordered_kinds, ordered_departments, rows


def summary(
    uris: Sequence[str],
    columns: Sequence[Column],
    ticks: set,
    noun: tuple[str, str] = ('entity', 'entities'),
) -> str:
    """``3 publishes · 2 playblasts · 1 render · 1 comp — 2 shots``, or ``Nothing ticked``."""
    counts = {kind: 0 for kind in KINDS}
    rows = 0
    for uri in uris:
        touched = False
        for column in columns:
            if (uri, column.key) in ticks:
                counts[column.kind] += 1
                touched = True
        rows += touched
    if not rows:
        return 'Nothing ticked'
    words = {
        PUBLISH: ('publish', 'publishes'),
        PLAYBLAST: ('playblast', 'playblasts'),
        RENDER: ('render', 'renders'),
        COMP: ('comp', 'comps'),
    }
    parts = [
        f"{counts[kind]} {words[kind][counts[kind] != 1]}"
        for kind in KINDS if counts[kind]
    ]
    return f"{' · '.join(parts)} — {rows} {noun[rows != 1]}"


def empty_columns(
    uris: Sequence[str],
    columns: Sequence[Column],
    states: Mapping[CellKey, str],
) -> set[str]:
    """Keys of the columns with nothing to do on any row: every cell ``NONE``.

    A department no entity has a workfile in is one of these; the dialog
    collapses them so the departments in use fit on screen. A column with
    a cell still ``PENDING`` is not empty yet, and with no rows nothing is.
    """
    if not uris:
        return set()
    return {
        column.key for column in columns
        if all(states.get((uri, column.key)) in (NONE, OFF) for uri in uris)
    }


#: The comp batch on This machine: larger than any range, so the comp runs
#: as one task. The local queue runs one task at a time, so splitting buys
#: nothing there and every task pays ~4 s of hython launch and hip load
#: (#44). The farm keeps the artist's batch.
LOCAL_COMP_BATCH = 1_000_000


def settings_for_backend(settings: dict, backend: str) -> dict:
    """A row's ``settings`` as sent to ``backend`` (``farm.backend``): on
    ``local`` a comp runs its whole range as one task; nothing else changes."""
    if backend != 'local' or not settings.get('comp'):
        return settings
    return dict(settings, comp_batch_size=LOCAL_COMP_BATCH)


def stale_ticks(stale: Mapping[str, Sequence[str]]) -> set:
    """The publish cells "Tick stale publishes" adds: each row's stale,
    unticked departments its previews compose, and nothing else."""
    return {
        (uri, publish_key(department))
        for uri, departments in stale.items() for department in departments
    }


def row_steps(uri: str, columns: Sequence[Column], ticks: set) -> list[tuple[str, str]]:
    """``(kind, label)`` of each ticked step on ``uri``, in column order:
    a publish by its department, a preview by its name."""
    return [
        (column.kind, column.label)
        for column in columns if (uri, column.key) in ticks
    ]


def kind_summary(
    kind: str,
    uris: Sequence[str],
    columns: Sequence[Column],
    ticks: set,
    noun: tuple[str, str] = ('entity', 'entities'),
) -> str:
    """A settings section's headline summary: who its settings apply to.

    ``2 shots`` for a preview; ``3 publishes, 2 shots`` for publish, where a
    row can tick several departments. Empty when nothing of ``kind`` is
    ticked.
    """
    keys = [column.key for column in columns if column.kind == kind]
    cells = sum(1 for uri in uris for key in keys if (uri, key) in ticks)
    rows = sum(1 for uri in uris if any((uri, key) in ticks for key in keys))
    if not rows:
        return ''
    who = f"{rows} {noun[rows != 1]}"
    if kind == PUBLISH and cells != rows:
        return f"{cells} publishes, {who}"
    return who


# ── context tabs ──────────────────────────────────────────

# The dialog's tabs, in the order they are shown. One grid per context: the
# department columns (and Playblast) differ between them, so they never share
# a grid, and Submit sends only the tab in front. Edits have no departments:
# their tab lists the edits with one step, Render Edit (see the end of this
# module).
CONTEXTS = ('assets', 'shots', 'edits')
EDITS = 'edits'


def context_noun(context: str) -> tuple[str, str]:
    """``('shot', 'shots')``, ``('asset', 'assets')`` or ``('edit', 'edits')``
    for counts and headers.

    Only the :data:`CONTEXTS` have a tab; any other is a ValueError rather
    than being counted as assets."""
    if context == 'shots':
        return ('shot', 'shots')
    if context == 'assets':
        return ('asset', 'assets')
    if context == EDITS:
        return ('edit', 'edits')
    raise ValueError(f'{context!r} is not a farm submission context')


def tab_seed(
    context: str,
    opened_context: str,
    uris: Sequence,
    department: str | None,
    kinds: Sequence[str],
) -> tuple[list, str | None, tuple[str, ...]]:
    """What the ``context`` tab's grid opens with: ``(uris, department, kinds)``.

    Only the tab the dialog was opened for is seeded. The other tab starts
    clean — nothing ticked and no department pinned — because the opened
    entities and the workfile's department belong to the opened context: an
    asset workfile's ``model`` says nothing about which shots to submit or
    how far to render them.
    """
    if context == opened_context:
        return list(uris), department, tuple(kinds)
    return [], None, ()


def tab_channels(
    context: str, opened_context: str, channels: Sequence[str] | None,
) -> tuple[str, ...] | None:
    """The Render channels the ``context`` tab opens checked with, when the
    opener named some (th::import_render's Render button); None lets the
    tab check its usual seed. Only the opened tab, like :func:`tab_seed`."""
    if context == opened_context and channels:
        return tuple(channels)
    return None


def ticked_rows(ticks: Iterable[CellKey]) -> int:
    """How many entities have at least one ticked cell."""
    return len({uri for uri, _key in ticks})


def tab_label(context: str, rows: int) -> str:
    """``Shots``, or ``Shots (3)`` while three shots have a ticked cell.

    The count is what shows that a tab you are not looking at still holds
    ticks, which Submit on the other tab leaves alone.
    """
    name = context.capitalize()
    return f"{name} ({rows})" if rows else name


# ── the Edits tab ─────────────────────────────────────────

# An edit's one step: render a finished published version into a movie on
# the farm (farm/pipelines/edit_render.py). A working version is never
# offered: it can change under the job.

def default_edit_version(published: Sequence[str]) -> str | None:
    """The version an edit's row offers first: its latest finished published
    version (``published`` oldest first), None when it has none, so its row
    cannot be ticked."""
    return published[-1] if published else None


def edit_render_tip(name: str, backend: str) -> str:
    """The Render Edit cell's tooltip: where the movie lands and where it
    is made, following the dialog's Run on (``farm`` or ``local``). It
    said "on the farm" whatever Run on was (#28)."""
    where = "on this machine" if backend == "local" else "on the render farm"
    return (
        f"Render this version into render:/edits/{name}/"
        f"{name}_edit_vNNNN.mp4 {where}."
    )


def edit_rows(
    ticked: Mapping[str, str],
    names: Mapping[str, str],
    pool_name: str,
    priority: int,
) -> list[dict]:
    """The plan rows of the Edits tab: one per ticked edit (``ticked`` maps
    its URI to the chosen version), in URI order, as
    ``batch_submit.submit_entity_batch`` takes them."""
    return [
        {
            'entity': {'uri': uri, 'name': names[uri], 'context': EDITS},
            'settings': {
                'version': ticked[uri],
                'pool_name': pool_name,
                'priority': priority,
            },
        }
        for uri in sorted(ticked)
    ]


def edit_summary(ticked: int) -> str:
    """``2 edit renders — 2 edits``, or ``Nothing ticked``."""
    if not ticked:
        return 'Nothing ticked'
    renders = 'edit render' if ticked == 1 else 'edit renders'
    edits = 'edit' if ticked == 1 else 'edits'
    return f"{ticked} {renders} — {ticked} {edits}"


# ── Resolved rows ─────────────────────────────────────────

#: The render_mode the Range checkboxes send, keyed by (preview, full range)
#: (``farm.specs.submission.RENDER_TASK_KEYS`` maps it to the render chains).
#: Neither ticked has no mode: submit refuses it.
RENDER_MODES = {
    (False, True): 'full',
    (True, False): 'first_middle_last',
    (True, True): 'preview_then_full',
}


def render_step(context: str, step: int) -> int:
    """The Render's Step as the form's field holds it; 1 on an asset's tab
    (a turntable renders on the studio's step, and the field is hidden)."""
    if context == 'assets':
        return 1
    return max(1, step)


def render_disabled(
    context: str, check: bool, frame_list: str | None, target: str | None = None,
) -> dict[str, str]:
    """``{key: why}`` for the Render settings the submit would ignore: those
    a ticked Check render (``check``, ``settings.check_disabled``, TP #134;
    the Step turns nothing off) or a multi-range Frame List
    (``settings.frame_list_disabled``, none while an Into version ``target``
    is picked, #92) turn off. None on an asset's tab."""
    if context == 'assets':
        return {}
    return {
        **resolve.check_disabled(check),
        **resolve.frame_list_disabled(frame_list, target),
    }


def comp_disabled(context: str, check: bool) -> dict[str, str]:
    """``{key: why}`` for the Comp settings the submit would ignore: those
    a ticked Check comp turns off (``settings.comp_check_disabled``). None
    on an asset's tab, which has no Comp."""
    if context == 'assets':
        return {}
    return resolve.comp_check_disabled(check)


def submit_refusal(rows, render_mode: str | None, channels) -> tuple[str, str] | None:
    """``(title, text)`` of why Submit cannot go ahead with the ticked
    ``rows`` (:class:`ResolvedRow`), the Range checkboxes' ``render_mode``
    and the checked render ``channels``; None when it can. Before the
    review, so the artist is not walked through rows that cannot go."""
    if not rows:
        return "Nothing ticked", "Tick at least one cell before submitting."
    renders = any(row.settings.get('render') for row in rows)
    if renders and render_mode is None:
        return (
            "No render range",
            "Tick Preview, Full range or both in the Render settings before submitting.",
        )
    if renders and not channels:
        return (
            "No channel to render",
            "Check at least one channel in the Render settings before submitting.",
        )
    return None


@dataclass(frozen=True)
class ResolvedRow:
    """One ticked row as it will be submitted.

    ``errors`` block the submit (``settings.entity_errors``, and a scene
    comp's); ``stale`` are the unticked departments needing work that a
    ticked preview composes; ``warnings`` the rest
    (``settings.entity_warnings``).
    """
    uri: str
    settings: dict
    warnings: tuple[str, ...]
    errors: tuple[str, ...]
    stale: tuple[str, ...]

    def shown(self) -> list[str]:
        """The Warnings column: blocking errors first (so an elided cell
        still shows them), then the stale departments, then the warnings."""
        stale = [stale_note(self.stale)] if self.stale else []
        return [*self.errors, *stale, *self.warnings]

    @property
    def tone(self) -> str:
        """How loudly the Warnings column speaks: ``'error'`` for a blocked
        row, ``'warning'`` for one with warnings, ``'note'`` when the only
        thing to say is a stale department (:func:`stale_note`): that is the
        artist's call, not a problem."""
        if self.errors:
            return 'error'
        if self.warnings:
            return 'warning'
        return 'note'

    def review(self, name: str, steps: list[tuple[str, str]]) -> ReviewRow:
        """The row on the review sheet, named ``name``, submitting ``steps``."""
        return ReviewRow(
            name=name, steps=steps, errors=list(self.errors),
            stale=list(self.stale), warnings=list(self.warnings),
        )

    def job_config(self, name: str, context: str, backend: str) -> dict:
        """What the runner submits for the row (``batch_submit``'s config),
        with the comp batch the form shows for ``backend`` (#44)."""
        return {
            'entity': {'uri': self.uri, 'name': name, 'context': context},
            'settings': settings_for_backend(self.settings, backend),
        }


def resolve_rows(
    *,
    uris: Sequence[str],
    columns: Sequence[Column],
    ticks: set,
    states: Mapping[CellKey, str],
    properties: Mapping[str, dict],
    statuses: Mapping[str, Any],
    scene_comps: Mapping[str, Any],
    form: dict,
    pinned: Sequence[str],
    fallbacks: dict,
    context: str,
) -> list[ResolvedRow]:
    """Every ticked row resolved, in grid order: the single source of truth
    for the Warnings column and the submit, so what the grid warns about is
    by construction what gets submitted.

    ``statuses`` are the rows' scans (``status.RowStatus``, missing until
    read); ``scene_comps`` the open workfile's comps without a
    th::import_render (#80, ``pipe.comp.SceneComp``: its ``settings()`` and
    ``aovs``), which a ticked Comp comps, reading the Render beside it.
    """
    requested = form[resolve.CHANNEL_LIST_KEY]
    rows = []
    for uri in uris:
        kinds = row_kinds(uri, columns, ticks)
        if not kinds:
            continue
        props = properties.get(uri, {})
        settings = finish_row_settings(
            resolve.resolve_settings(
                props, sections=kinds, form=form, pinned=pinned, fallbacks=fallbacks,
            ),
            row_publish_departments(uri, columns, ticks),
        )
        status = statuses.get(uri)
        rendered = None if status is None else status.rendered
        warnings = resolve.entity_warnings(
            props, settings,
            departments=list(props.get('departments') or []) or None,
            requested=requested,
            staged=None if status is None or status.error else status.staged,
            turntable=context == 'assets', rendered=rendered,
        )
        errors = resolve.entity_errors(
            props, settings, requested=requested, rendered=rendered,
        )
        scene = scene_comps.get(uri)
        if scene is not None and settings.get('comp'):
            settings['comp_scene'] = scene.settings()
            errors = errors + scene_comp_errors(settings, scene.aovs)
        stale = unpublished_upstream(
            uri, columns, ticks, states,
            cuts={
                PLAYBLAST: settings.get('pb_department'),
                RENDER: settings.get('render_department'),
            },
        )
        rows.append(ResolvedRow(
            uri=uri, settings=settings, warnings=tuple(warnings),
            errors=tuple(errors), stale=tuple(stale),
        ))
    return rows
