"""The department pool editor's working copy, without Qt (#122).

The pool editor on Settings > Projects (``asset_browser.departments``)
holds a working copy of one project's pool, one list of :class:`Entry` per
context, and writes it on Apply. This module is the part of it that needs
no widget:

- :func:`batch_names` reads what was typed into the editor's Add field
  (several names in one go: ``track, notes`` or one per line) into the
  names to add and the ones refused, with why;
- :func:`insert_entries` places new departments after the selection;
- :func:`operations` turns the working copy into the writes Apply makes,
  and only those: removals, additions, the flags that changed, then the
  order when it changed; :func:`apply_operations` makes them through
  ``config.department``;
- :func:`order_changed` says whether a department that already existed
  moved, which the editor confirms first, because pool order is the
  pipeline order.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, replace
from typing import Iterable, Sequence

from tumblepipe.config import department as dept_mod

#: What separates the names typed into the Add field.
_SEPARATORS = re.compile(r'[\s,;]+')


@dataclass
class Entry:
    """A working-copy department: written on Apply, not on edit."""
    name: str
    independent: bool = False
    publishable: bool = True
    renderable: bool = False
    generated: bool = False
    enabled: bool = True
    short: str = ''
    is_new: bool = False

    @classmethod
    def of(cls, department) -> 'Entry':
        """A pool department (``config.department.Department``) as an entry."""
        return cls(
            name=department.name,
            independent=department.independent,
            publishable=department.publishable,
            renderable=department.renderable,
            generated=department.generated,
            enabled=department.enabled,
            short=department.short or '',
        )

    def flags(self) -> dict:
        """Its :data:`config.department.FLAGS`, as ``add_department_in`` takes them."""
        return {flag: getattr(self, flag) for flag in dept_mod.FLAGS} | {
            'short': self.short or None}


def new_entry(name: str) -> Entry:
    """A department added in the editor: publishable and enabled, nothing
    else, as the one-at-a-time Add… made it."""
    return Entry(name=name, is_new=True)


def parse_names(text: str) -> list[str]:
    """The names in ``text``, split on commas, semicolons, spaces and new
    lines, each once (first spelling first)."""
    return list(dict.fromkeys(part for part in _SEPARATORS.split(text or '') if part))


def batch_names(text: str, existing: Iterable[str]) -> tuple[list[str], list[tuple[str, str]]]:
    """What the Add field's ``text`` adds to a pool holding ``existing``.

    Returns the names to add, in the order typed, and ``(name, why)`` for
    each refused: a name ``config.department.validate_name`` refuses (a
    reserved pseudo-department, a Windows device name, a path separator),
    or one the pool, or an earlier name typed, already has, case ignored
    (a department is a folder, and on Windows ``FX`` and ``fx`` are one).
    """
    taken = {name.casefold(): name for name in existing}
    added: list[str] = []
    refused: list[tuple[str, str]] = []
    for name in parse_names(text):
        try:
            dept_mod.validate_name(name)
        except ValueError as exc:
            refused.append((name, str(exc)))
            continue
        twin = taken.get(name.casefold())
        if twin is not None:
            refused.append((name, (
                f"'{name}' is already in the pool" if twin == name
                else f"'{name}' differs only by case from '{twin}'"
            )))
            continue
        taken[name.casefold()] = name
        added.append(name)
    return added, refused


def insert_entries(
    entries: Sequence[Entry], names: Sequence[str], after: int | None,
) -> tuple[list[Entry], list[int]]:
    """``entries`` with a :func:`new_entry` for each of ``names`` inserted
    after row ``after`` (None: at the end), in the order given; and the
    rows they landed on."""
    at = len(entries) if after is None else max(0, min(after + 1, len(entries)))
    out = list(entries[:at]) + [new_entry(n) for n in names] + list(entries[at:])
    return out, list(range(at, at + len(names)))


def move_entry(entries: Sequence[Entry], row: int, target: int) -> tuple[list[Entry], int]:
    """``entries`` with row ``row`` dropped before row ``target`` (a drag:
    ``len(entries)`` drops it last); and the row it lands on."""
    out = list(entries)
    if not 0 <= row < len(out):
        return out, row
    target = max(0, min(target, len(out)))
    entry = out.pop(row)
    if target > row:
        target -= 1
    out.insert(target, entry)
    return out, target


# ── Apply ────────────────────────────────────────────────────────────────


@dataclass(frozen=True)
class Remove:
    name: str


@dataclass(frozen=True)
class Add:
    name: str
    flags: tuple   # sorted (flag, value) pairs


@dataclass(frozen=True)
class SetFlag:
    name: str
    flag: str
    value: object


@dataclass(frozen=True)
class Reorder:
    names: tuple


Operation = Remove | Add | SetFlag | Reorder


def operations(live: Sequence, working: Sequence[Entry]) -> list[Operation]:
    """The writes that make the pool ``live`` (departments as the store
    lists them, disabled ones included, in pool order) into ``working``.

    Departments only ``live`` has are removed and those only ``working``
    has are added (appended, with their flags); a department in both gets
    only the flags that differ (``config.department.flag_changes``: an
    empty short and none are the same). The order is written last, and
    only when the pool would not already be in ``working``'s order."""
    live_names = [d.name for d in live]
    by_name = {d.name: d for d in live}
    wanted = [d.name for d in working]
    ops: list[Operation] = [Remove(n) for n in live_names if n not in set(wanted)]
    for entry in working:
        if entry.name not in by_name:
            ops.append(Add(entry.name, tuple(sorted(entry.flags().items()))))
            continue
        for flag, value in dept_mod.flag_changes(by_name[entry.name], entry).items():
            ops.append(SetFlag(entry.name, flag, value))
    after = [n for n in live_names if n in set(wanted)] + [n for n in wanted if n not in by_name]
    if after != wanted:
        ops.append(Reorder(tuple(wanted)))
    return ops


def apply_operations(store, context: str, ops: Iterable[Operation]) -> None:
    """Make ``ops`` (:func:`operations`) on ``context``'s pool, in order."""
    for op in ops:
        if isinstance(op, Remove):
            dept_mod.remove_department_in(store, context, op.name)
        elif isinstance(op, Add):
            dept_mod.add_department_in(store, context, op.name, **dict(op.flags))
        elif isinstance(op, SetFlag):
            dept_mod.set_flag_in(store, context, op.name, op.flag, op.value)
        elif isinstance(op, Reorder):
            dept_mod.reorder_departments_in(store, context, list(op.names))
        else:
            raise TypeError(f'Not a pool operation: {op!r}')


def load_entries(store, context: str) -> list[Entry]:
    """``context``'s pool as the editor's working copy, disabled ones
    included (bringing them back is what the editor is for)."""
    return [Entry.of(d) for d in dept_mod.list_departments_in(store, context, include_disabled=True)]


def order_changed(original: Sequence[str], working: Sequence[Entry]) -> bool:
    """Did a department that already existed move relative to the others?

    Adding new departments anywhere, or removing one, is not a reorder:
    nothing that stays changed position relative to the rest. A department
    removed and added again under its old name is the old one to Apply (its
    work and its place in every staged build), so where it lands counts."""
    after = [d.name for d in working]
    return [n for n in after if n in original] != [n for n in original if n in after]


def copy_entries(entries: Iterable[Entry]) -> list[Entry]:
    return [replace(e) for e in entries]
