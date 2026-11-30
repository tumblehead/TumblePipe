"""What the Entity Editor remembers of its layout between openings.

Pure: no Qt, no prefs file. The window reads and writes one dict through
its ``EntityEditorSource`` (``PipelinePrefs.entity_editor``, written with
``update_prefs``), shaped here::

    {
        "details": true,                      # the side panel shown
        "splitter": {"shots": [820, 360]},    # table and side panel widths, per tab
        "columns": {"shots": {"order": [...], "hidden": [...]}},
        "presets": {"shots": {"Lighting": ["fps", "render_pins", ...]}},
    }

``presets`` are the artist's saved column sets (#118), per tab: under a
name, the shown columns besides the locked ones, left to right. The prefs
file is the artist's own, so presets are per user.

Anything else in it, or a value of the wrong shape (a hand edit, an older
or newer editor), is ignored rather than trusted: :func:`column_layout`
and :func:`preset_layout` always give every column once, the locked ones
(the frozen group and name) first and shown, whatever the dict holds.
"""

from __future__ import annotations

from typing import Iterable, Mapping, Sequence

DETAILS = 'details'
SPLITTER = 'splitter'
COLUMNS = 'columns'
ORDER = 'order'
HIDDEN = 'hidden'
PRESETS = 'presets'
#: The longest preset name kept (a menu entry, not a paragraph).
PRESET_NAME_LIMIT = 60


def _mapping(value) -> Mapping:
    return value if isinstance(value, Mapping) else {}


def _names(value) -> list[str]:
    if not isinstance(value, (list, tuple)):
        return []
    return [v for v in value if isinstance(v, str)]


def details_shown(data) -> bool:
    """Whether the side panel shows; shown unless it was hidden."""
    value = _mapping(data).get(DETAILS, True)
    return value if isinstance(value, bool) else True


def splitter_sizes(data, tab: str) -> list[int] | None:
    """The remembered table and side panel widths of ``tab``: two whole
    numbers, the panel's above 0; None when there are none to trust."""
    sizes = _mapping(_mapping(data).get(SPLITTER)).get(tab)
    if not isinstance(sizes, (list, tuple)) or len(sizes) != 2:
        return None
    if not all(isinstance(v, int) and not isinstance(v, bool) and 0 <= v < 100_000 for v in sizes):
        return None
    if sizes[0] <= 0 or sizes[1] <= 0:
        return None
    return [int(sizes[0]), int(sizes[1])]


def column_layout(
    columns: Sequence[str], data, tab: str, locked: Iterable[str] = (),
) -> tuple[list[str], set[str]]:
    """``tab``'s columns in the order to show them, and those hidden.

    The order is every one of ``columns`` once: the ``locked`` ones first,
    in their own order, then the remembered order of the rest, then any
    column the editor gained since, each after the column it follows by
    default. Locked columns are never hidden; nor is every other column (a
    table showing nothing but its names is no use)."""
    locked = [c for c in columns if c in set(locked)]
    saved = _mapping(_mapping(_mapping(data).get(COLUMNS)).get(tab))
    known = set(columns)
    order = list(locked)
    for name in _names(saved.get(ORDER)):
        if name in known and name not in order:
            order.append(name)
    for i, name in enumerate(columns):
        if name in order:
            continue
        # After the nearest column before it by default that is placed.
        before = next((c for c in reversed(columns[:i]) if c in order), None)
        order.insert(order.index(before) + 1 if before is not None else len(locked), name)
    hidden = {n for n in _names(saved.get(HIDDEN)) if n in known and n not in locked}
    if hidden and hidden >= known - set(locked):
        hidden = set()
    return order, hidden


def preset_name(text) -> str:
    """A preset name as kept: trimmed, inner runs of space made one."""
    return ' '.join(str(text).split()) if isinstance(text, str) else ''


def preset_name_problem(text) -> str:
    """Why ``text`` cannot name a preset, or ''."""
    name = preset_name(text)
    if not name:
        return 'Name the column preset'
    if len(name) > PRESET_NAME_LIMIT:
        return f'Keep the name to {PRESET_NAME_LIMIT} characters'
    return ''


def _presets(data, tab: str) -> dict[str, list[str]]:
    found = _mapping(_mapping(_mapping(data).get(PRESETS)).get(tab))
    return {
        name: _names(shown) for name, shown in found.items()
        if isinstance(name, str) and not preset_name_problem(name)
        and preset_name(name) == name and isinstance(shown, (list, tuple))
    }


def preset_names(data, tab: str) -> list[str]:
    """``tab``'s saved column presets, by name, case ignored."""
    return sorted(_presets(data, tab), key=lambda n: (n.casefold(), n))


def preset_layout(
    columns: Sequence[str], data, tab: str, name: str, locked: Iterable[str] = (),
) -> tuple[list[str], set[str]] | None:
    """The order and hidden columns preset ``name`` of ``tab`` gives, or
    None when there is no such preset.

    The locked columns come first, then the preset's columns as saved,
    then the rest, hidden, in their default order: a column the editor
    gained since the preset was saved stays hidden, as it was not among
    the ones saved. A preset naming none of today's columns shows them
    all, as a table showing nothing but its names is no use."""
    saved = _presets(data, tab).get(name)
    if saved is None:
        return None
    locked = [c for c in columns if c in set(locked)]
    known = set(columns)
    order = list(locked)
    for column in saved:
        if column in known and column not in order:
            order.append(column)
    shown = set(order)
    if len(order) == len(locked):
        return list(columns), set()
    order += [c for c in columns if c not in shown]
    return order, known - shown


def remember(data, **changes) -> dict:
    """A copy of ``data`` (junk dropped to a dict) with ``changes`` made:
    ``details=bool``, ``splitter=(tab, [a, b])``,
    ``columns=(tab, order, hidden)``, ``reset_columns=tab``,
    ``save_preset=(tab, name, order, hidden, locked)`` (the shown columns
    besides ``locked``, in ``order``; a preset of that name is replaced)
    and ``delete_preset=(tab, name)``."""
    out = {k: v for k, v in _mapping(data).items() if isinstance(k, str)}
    if 'details' in changes:
        out[DETAILS] = bool(changes['details'])
    if 'splitter' in changes:
        tab, sizes = changes['splitter']
        found = dict(_mapping(out.get(SPLITTER)))
        found[tab] = [int(v) for v in sizes]
        out[SPLITTER] = found
    if 'columns' in changes:
        tab, order, hidden = changes['columns']
        found = dict(_mapping(out.get(COLUMNS)))
        found[tab] = {ORDER: list(order), HIDDEN: sorted(hidden)}
        out[COLUMNS] = found
    if 'reset_columns' in changes:
        found = dict(_mapping(out.get(COLUMNS)))
        found.pop(changes['reset_columns'], None)
        out[COLUMNS] = found
    if 'save_preset' in changes:
        tab, name, order, hidden, locked = changes['save_preset']
        problem = preset_name_problem(name)
        if problem:
            raise ValueError(problem)
        mine = _presets(out, tab)
        left_out = set(hidden) | set(locked)
        mine[preset_name(name)] = [c for c in order if c not in left_out]
        out[PRESETS] = {**_mapping(out.get(PRESETS)), tab: mine}
    if 'delete_preset' in changes:
        tab, name = changes['delete_preset']
        mine = _presets(out, tab)
        mine.pop(name, None)
        out[PRESETS] = {**_mapping(out.get(PRESETS)), tab: mine}
    return out
