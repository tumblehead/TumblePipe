"""Drive the department pool editor offscreen (#122).

Remy, 2026-11-30: "I think the Department window could use a little boost.
It's very barebones and doesn't allow to add new departments quickly."

On a temp project with workfiles and exports on disk:

- the Work column fills in from a worker thread: "…" first, then how many
  shots have work in each department, and "none" where nothing does;
- the Add field adds several departments in one go after the selection,
  leaves a reserved name and a case twin in the field and says why;
- a flag ticked in the table and a short label typed into it reach the
  working copy, and a retired department greys;
- dragging a row drops it where it was let go; Move Up does the same one
  step at a time;
- Apply asks first when a department that already existed moved, and a
  No writes nothing; a Yes writes the pool exactly as the table shows it;
- Remove names the work a department has, and a read-only pool takes no
  edits.

Runs under Houdini's bundled Python (PySide6, no licence):
``tests/test_department_pool_editor`` runs it. Prints OK/FAIL per check,
then PASS; exits 1 on any FAIL.
"""

import os
import sys
import time
from pathlib import Path
from types import SimpleNamespace

if os.environ.get('HOUDINI_BIN'):
    os.add_dll_directory(os.environ['HOUDINI_BIN'])

REPO = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(REPO / 'tests'))

import _harness  # noqa: E402  (temp project, python/ on sys.path)
from _harness import reset_project  # noqa: E402

from PySide6.QtCore import QMimeData, QPointF, Qt  # noqa: E402
from PySide6.QtGui import QDropEvent  # noqa: E402
from PySide6.QtWidgets import QApplication, QMessageBox  # noqa: E402

from tumblepipe.api import default_client  # noqa: E402
from tumblepipe.config import department as dept  # noqa: E402

app = QApplication.instance() or QApplication(sys.argv)

from tumblepipe.asset_browser import departments as pool_ui  # noqa: E402
from tumblepipe.asset_browser.projects import ProjectConfig  # noqa: E402

failures = []
escaped = []


def check(name: str, ok: bool, detail: object = '') -> None:
    print(f'{"OK  " if ok else "FAIL"} {name}' + (f'  ({detail})' if detail and not ok else ''))
    if not ok:
        failures.append(name)


def _escaped(kind, value, tb):
    escaped.append(f'{kind.__name__}: {value}')
    sys.__excepthook__(kind, value, tb)


sys.excepthook = _escaped
asked = []
answers = []


def _question(*args, **kwargs):
    asked.append(args[2] if len(args) > 2 else '')
    return answers.pop(0) if answers else QMessageBox.Yes


QMessageBox.question = staticmethod(_question)
QMessageBox.warning = staticmethod(lambda *a, **k: _question(*a, **k))


def wait(until, seconds: float = 20.0) -> bool:
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        app.processEvents()
        if until():
            return True
        time.sleep(0.02)
    return until()


# ── A project with work on disk ────────────────────────────────────────────

reset_project()
config = default_client().config
root = _harness.PROJECT_PATH
for shot, depts in (('SH010', ('layout', 'animation')), ('SH020', ('layout',))):
    for name in depts:
        folder = root / 'shots' / 'sq010' / shot / name
        folder.mkdir(parents=True, exist_ok=True)
        (folder / f'sq010_{shot}_{name}_v0001.hip').write_bytes(b'')
(root / 'export' / 'shots' / 'sq010' / 'SH030' / 'default' / 'light' / 'v0001').mkdir(parents=True)
project = ProjectConfig(
    name='verify', project_path=str(root), pipeline_path=str(REPO),
    config_path=str(root / '_config'),
)
refreshed = []
editor = pool_ui.DepartmentPoolEditor(
    refresh=SimpleNamespace(detail=lambda: refreshed.append('detail')),
    invalidate_cache=lambda: refreshed.append('cache'),
)
editor.resize(900, 600)
editor.show()
editor.set_project(project, editable=True)
table = editor._table
COL = {name: i for i, name in enumerate(pool_ui.COLUMNS)}


def names() -> list[str]:
    return [table.item(r, COL['name']).text() for r in range(table.rowCount())]


def cell(name: str, column: str):
    return table.item(names().index(name), COL[column])


original = dept.list_department_names_in(config, 'shots')
check('#122 the table shows the shot pool in pipeline order', names() == original, names())
check('#122 the Work column says it is counting at first, or has counted',
      cell('layout', 'work').text() in ('…', '2 shots'), cell('layout', 'work').text())
check('#122 the work count arrives from the worker thread', wait(editor.work_counted))
check('#122 Work counts the shots with a workfile or an export in each department',
      cell('layout', 'work').text() == '2 shots' and cell('animation', 'work').text() == '1 shot'
      and cell('light', 'work').text() == '1 shot' and cell('crowd', 'work').text() == 'none',
      [cell(n, 'work').text() for n in ('layout', 'animation', 'light', 'crowd')])

# ── Several at once ────────────────────────────────────────────────────────

table.setCurrentCell(names().index('layout'), 0)
editor._add_edit.setText('track, notes\nroot  LAYOUT')
editor._on_add()
app.processEvents()
at = names().index('layout')
check('#122 Add puts several departments in after the selection, in the order typed',
      names()[at + 1:at + 3] == ['track', 'notes'], names())
check('#122 a reserved name and a case twin stay in the field, saying why',
      editor._add_edit.text() == 'root LAYOUT' and editor._refused.isVisibleTo(editor)
      and 'reserved' in editor._refused.text() and "differs only by case from 'layout'" in editor._refused.text(),
      (editor._add_edit.text(), editor._refused.text()))
check('#122 a new department is publishable and enabled, nothing else, and shows no work',
      cell('track', 'publishable').checkState() == Qt.Checked
      and cell('track', 'enabled').checkState() == Qt.Checked
      and cell('track', 'renderable').checkState() == Qt.Unchecked
      and cell('track', 'work').text() == '')
check('#122 Apply lights up', editor._apply_btn.isEnabled())

# ── Flags in place ─────────────────────────────────────────────────────────

editor.set_flag('notes', 'publishable', False)
editor.set_flag('track', 'short', 'trk')
editor.set_flag('crowd', 'enabled', False)
app.processEvents()
entries = {e.name: e for e in editor._depts()}
check('#122 a ticked flag and a typed short label reach the working copy',
      entries['notes'].publishable is False and entries['track'].short == 'trk'
      and entries['crowd'].enabled is False)
check('#122 a retired department greys in the table',
      cell('crowd', 'name').foreground().color().name().lower() == pool_ui.QColor(pool_ui.TEXT_DIM).name().lower())

# ── Drag and Move Up ───────────────────────────────────────────────────────

before = names()
row = before.index('light')
target = before.index('layout')
table.setCurrentCell(row, 0)
point = table.visualItemRect(table.item(target, 0)).topLeft()
point.setY(point.y() + 2)
drop = QDropEvent(QPointF(point), Qt.MoveAction, QMimeData(), Qt.LeftButton, Qt.NoModifier)
original_source = QDropEvent.source
QDropEvent.source = lambda self: table
table.dropEvent(drop)
QDropEvent.source = original_source
app.processEvents()
app.processEvents()
expect = [n for n in before if n != 'light']
expect.insert(expect.index('layout'), 'light')
check('#122 a row dragged onto the top half of another lands before it',
      names() == expect and names()[table.currentRow()] == 'light', names())
table.setCurrentCell(names().index('notes'), 0)
editor._on_move_up()
app.processEvents()
check('#122 Move Up moves the selected row one place',
      names().index('notes') == names().index('track') - 1, names())

# ── Apply, with the reorder confirmed ─────────────────────────────────────

answers[:] = [QMessageBox.No]
editor._on_apply()
check('#122 a reorder of existing departments is confirmed first; No writes nothing',
      any('reordered' in a for a in asked)
      and dept.list_department_names_in(config, 'shots') == original)
shown = names()
answers[:] = [QMessageBox.Yes]
editor._on_apply()
app.processEvents()
stored = dept.list_departments_in(config, 'shots', include_disabled=True)
by_name = {d.name: d for d in stored}
check('#122 Yes writes the pool as the table showed it',
      [d.name for d in stored] == shown and by_name['notes'].publishable is False
      and by_name['track'].short == 'trk' and by_name['crowd'].enabled is False,
      [d.name for d in stored])
check('#122 the editor shows the written pool, nothing pending, still selected',
      names() == shown and not editor.dirty() and not editor._apply_btn.isEnabled())
check('#122 the browser was refreshed', 'cache' in refreshed and 'detail' in refreshed)
check('#122 the work is counted again after Apply', wait(editor.work_counted))

# ── Remove names the work; read-only takes no edits ────────────────────────

asked.clear()
answers[:] = [QMessageBox.No]
table.setCurrentCell(names().index('layout'), 0)
editor._on_remove()
check('#122 Remove says what work the department has, and No keeps it',
      asked and 'It has work on 2 shots' in asked[-1] and 'layout' in names(), asked[-1:])
editor.set_project(project, editable=False, note='Read-only: only owners and admins can change project defaults.')
check('#122 read-only: no ticks, no drag, no Add', not (cell('layout', 'renderable').flags() & Qt.ItemIsUserCheckable)
      and not table.dragEnabled() and not editor._add_edit.isEnabled())

editor.close()
app.processEvents()
check('no Python exception escaped into Qt', not escaped, escaped)
print('PASS' if not failures else f'FAILED: {len(failures)}')
sys.stdout.flush()
sys.exit(1 if failures else 0)
