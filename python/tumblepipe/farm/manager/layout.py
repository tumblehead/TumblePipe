"""What the Farm Manager remembers of its layout, and how its hidden filters read (#145).

Remy, 2026-12-02 (tumblepipe__rfe): "Currently you have to have all windows
open at all times. Would be nice to have a similar system to the asset
browser with buttons to toggle panels. The current top of the farm manager
is all filter settings and could be moved under a filter button".

The job list is always shown; the other panels each have a toggle button,
as the asset browser's panels do. The filters fold away under a **Filters**
button, which counts the filters that are not at their defaults, so a
folded filter that hides jobs is never a surprise.

The window's size on a first opening is here too (:func:`fit_to_screen`):
its default grows with Houdini's UI scale and is held to the screen.

Pure: no Qt, no prefs file. The window reads and writes one dict
(``PipelinePrefs.farm_manager``, written with ``update_prefs``, so the
artist's own), shaped here::

    {
        "panels": {"details": true, "tasks": true, "log": true, "workers": false},
        "filters_open": false,
    }

Anything else in it, or a value of the wrong shape (a hand edit, an older
or newer window), is ignored: a panel not remembered shows as by default.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Mapping

DETAILS = 'details'
TASKS = 'tasks'
LOG = 'log'
WORKERS = 'workers'
#: The panels with a toggle, in toolbar order (the job list has none: it is the window).
PANELS = (DETAILS, TASKS, LOG, WORKERS)
#: Shown on a first opening: the window as it was before the toggles, the
#: Workers panel (new) folded away.
DEFAULT_SHOWN = {DETAILS: True, TASKS: True, LOG: True, WORKERS: False}
#: The toolbar's tooltips, by panel.
PANEL_LABELS = {DETAILS: 'Job details', TASKS: 'Tasks', LOG: 'Log', WORKERS: 'Workers'}

PANELS_KEY = 'panels'
FILTERS_OPEN = 'filters_open'


def _mapping(value) -> Mapping:
    return value if isinstance(value, Mapping) else {}


def panels_shown(data) -> dict[str, bool]:
    """Every panel, shown or not: as remembered, else as by default."""
    saved = _mapping(_mapping(data).get(PANELS_KEY))
    return {
        panel: saved[panel] if isinstance(saved.get(panel), bool) else DEFAULT_SHOWN[panel]
        for panel in PANELS
    }


def filters_open(data) -> bool:
    """Whether the filters are unfolded: folded unless remembered open."""
    value = _mapping(data).get(FILTERS_OPEN, False)
    return value if isinstance(value, bool) else False


def remember(data, *, panel: str | None = None, shown: bool | None = None,
             opened: bool | None = None) -> dict:
    """``data`` with one panel's visibility and/or the filters' fold
    changed; a copy, keys it does not know kept. An unknown panel raises."""
    out = dict(_mapping(data))
    if panel is not None:
        if panel not in PANELS:
            raise ValueError(f'Unknown Farm Manager panel: {panel!r}')
        if not isinstance(shown, bool):
            raise ValueError(f'A panel is shown or not, not {shown!r}')
        panels = dict(_mapping(out.get(PANELS_KEY)))
        panels[panel] = shown
        out[PANELS_KEY] = panels
    if opened is not None:
        out[FILTERS_OPEN] = bool(opened)
    return out


# ── the filters ───────────────────────────────────────────

@dataclass(frozen=True)
class Filters:
    """The folding filters' values. The name filter stays on the toolbar,
    always in view, so it is not one of them."""
    source: str | None = None       # None (every job), 'local' or 'farm'
    mine: bool = False
    this_project: bool = False
    hide_finished: bool = False


#: How the Show menu words each source.
SOURCE_LABELS = {None: 'All jobs', 'local': 'This machine', 'farm': 'Render farm'}


def default_filters(user: str, project: str) -> Filters:
    """What the filters start at: every source, only the user's jobs and
    only this project's (each only when the session has one), finished
    jobs shown."""
    return Filters(source=None, mine=bool(user), this_project=bool(project), hide_finished=False)


def changed_filters(current: Filters, default: Filters, project: str = '') -> list[str]:
    """The filters away from ``default``, worded for the Filters button's
    tooltip, in the order they are laid out."""
    out = []
    if current.source != default.source:
        out.append(f'Show: {SOURCE_LABELS.get(current.source, current.source)}')
    if current.mine != default.mine:
        out.append('Only mine: on' if current.mine else 'Only mine: off')
    if current.this_project != default.this_project:
        name = f'Only {project}' if project else 'Only this project'
        out.append(f'{name}: on' if current.this_project else f'{name}: off')
    if current.hide_finished != default.hide_finished:
        out.append('Hide finished: on' if current.hide_finished else 'Hide finished: off')
    return out


def filters_button_text(changed: list[str]) -> str:
    """The Filters button: its count of filters away from their defaults."""
    return f'Filters ({len(changed)})' if changed else 'Filters'


def filters_tip(changed: list[str]) -> str:
    if not changed:
        return 'Show the filters (all at their defaults)'
    return 'Filters not at their defaults:\n' + '\n'.join(f'  {line}' for line in changed)


# ── the window's size ─────────────────────────────────────

#: The window's size on a first opening, and the least it shrinks to, at
#: Houdini's UI scale 1: the window multiplies both by the scale (2.0 is
#: 2800 x 1720), since its text and buttons grow with it.
DEFAULT_SIZE = (1400, 860)
MINIMUM_SIZE = (980, 620)
#: What a size fitted to the screen leaves clear on each side, at UI scale
#: 1: room for the window's title bar and frame, which its size leaves out.
SCREEN_MARGIN = 32


def fit_to_screen(size: tuple[int, int], available: tuple[int, int],
                  margin: int) -> tuple[int, int]:
    """``size`` made to fit a screen whose free area (the taskbar left out)
    is ``available``: each side as wanted when it fits with ``margin``
    clear either side, else the screen's side less the margins. A margin
    bigger than a quarter of a small screen gives way to it, so the window
    keeps at least half of that side. Never above ``size`` or the screen,
    never below 1."""
    return tuple(
        max(1, min(want, max(side - 2 * margin, side // 2)))
        for want, side in zip(size, available)
    )
