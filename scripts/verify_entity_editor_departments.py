"""Drive the Entity Editor's Departments column offscreen (#121).

Remy, 2026-11-30: "I'm missing a departments column in the entity editor.
Would be nice to be able to make sets not have rigging and blendshapes
departments for example. If I rightclick an entity to edit it's
departments it says it's inheriting but I don't know where from."

- the Assets tab has a Departments column, in the column menu and in a
  saved column preset;
- a category's row ticks its departments; its assets show them dim,
  pending until Apply, and their tooltip names the category and what it
  leaves out;
- an asset overrides (several selected at once), Inherit puts it back, and
  Undo and Redo step through it;
- Apply writes the category's list on the category, an asset's own on the
  asset, and nothing on the assets that inherit;
- the browser card's Departments dialog agrees: an asset ticked as it
  inherits stores nothing, and its Inherit drops the asset's own list.

Runs under Houdini's bundled Python (PySide6, no licence) against its own
temp project (tests/_harness): ``tests/test_entity_editor_departments``
runs it. Prints OK/FAIL per check, then PASS; exits 1 on any FAIL.
"""

import os
import sys
from pathlib import Path
from types import SimpleNamespace

if os.environ.get('HOUDINI_BIN'):
    os.add_dll_directory(os.environ['HOUDINI_BIN'])

REPO = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(REPO / 'tests'))

import _harness  # noqa: E402,F401  (temp project, python/ on sys.path)
from _harness import reset_project  # noqa: E402

from PySide6.QtCore import QItemSelectionModel, Qt  # noqa: E402
from PySide6.QtWidgets import QApplication, QDialog, QMessageBox  # noqa: E402

from tumblepipe.api import default_client  # noqa: E402
from tumblepipe.config import department as dept  # noqa: E402
from tumblepipe.config import entity_sheet as es  # noqa: E402

app = QApplication.instance() or QApplication(sys.argv)

from tumblepipe.asset_browser import departments as browser_depts  # noqa: E402
from tumblepipe.asset_browser import entity_editor as ee  # noqa: E402
from tumblepipe.asset_browser import entity_editor_dialogs as eed  # noqa: E402
from tumblepipe.asset_browser import entity_editor_widgets as eew  # noqa: E402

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
QMessageBox.question = staticmethod(lambda *a, **k: QMessageBox.Yes)
QMessageBox.information = staticmethod(lambda *a, **k: QMessageBox.Ok)


# ── A project ──────────────────────────────────────────────────────────────

reset_project()
config = default_client().config
ASSETS = es.ASSETS_URI
for category, names in (('SET', ('house', 'tree')), ('PROP', ('rock',))):
    if config.get_own_properties(ASSETS / category) is None:
        config.add_entity(ASSETS / category, {})
    for name in names:
        config.add_entity(ASSETS / category / name, {'name': name})
POOL = [d.name for d in dept.list_departments_in(config, 'assets', include_generated=False)]
SET_SCOPE = [n for n in POOL if n not in ('rig', 'blendshape')]
saved_layouts = []
source = ee.EntityEditorSource(
    project='verify', config=config,
    retire=lambda uri: None, rename=lambda uri, name: None,
    rename_blocker=lambda uri: '', on_applied=lambda: None,
    load_layout=dict, save_layout=lambda data: saved_layouts.append(data),
)
window = ee.EntityEditorWindow(source, kind='assets')
window.show()
app.processEvents()
assets = window.panes['assets']
D = es.DEPARTMENTS

# The tick dialog, answered by ``answer`` instead of a person.
answer = {}
opened = []


def _exec(dialog):
    opened.append(dialog)
    how = answer.get('how')
    if how == 'cancel':
        return QDialog.Rejected
    if how == 'inherit':
        dialog._on_inherit()
        return QDialog.Accepted
    for name, box in dialog.boxes.items():
        box.setChecked(name in answer['ticks'])
    dialog._on_ok()
    return QDialog.Accepted


eed.DepartmentsDialog.exec = _exec


def group_index(group):
    for row in range(assets.proxy.rowCount()):
        index = assets.proxy.index(row, assets.columns.index(D))
        if assets._row_id(index) == es.GroupKey(group):
            return index
    raise LookupError(group)


def row_of(group, name):
    return next(r for r in assets.sheet.rows if r.group == group and r.name == name)


def cell(group, name):
    return assets.index_of(row_of(group, name).id, D)


def select(*rows):
    model = assets.table.selectionModel()
    model.clearSelection()
    for row in rows:
        model.select(assets.index_of(row.id, D), QItemSelectionModel.Select)
    app.processEvents()


# ── The column ─────────────────────────────────────────────────────────────

check('#121 the Assets tab has a Departments column after Animatable',
      D in assets.columns and assets.columns.index(D) == assets.columns.index(es.ANIMATABLE) + 1,
      assets.columns)
check('#121 the Shots tab has none (shots have Departments off)',
      D not in window.panes['shots'].columns)
menu = assets.header_menu()
entry = next((a for a in menu.actions() if a.data() == D), None)
check('#121 the column menu lists it, ticked', entry is not None and entry.isChecked()
      and entry.text() == 'Departments', entry and entry.text())
assets.set_column_shown(D, False)
check('#121 unticking hides it', assets.table.horizontalHeader().isSectionHidden(assets.columns.index(D)))
assets.set_column_shown(D, True)
house = cell('SET', 'house')
check('#121 an asset of a category that chose nothing shows "all", inherited',
      house.data() == 'all' and house.data(Qt.ForegroundRole) == eew._INHERITED,
      house.data())
check('#121 its tooltip says it uses every department',
      'Uses every department' in (house.data(Qt.ToolTipRole) or ''), house.data(Qt.ToolTipRole))
check('#121 the cell opens a dialog (no line edit)',
      bool(house.flags() & Qt.ItemIsEditable))

# ── A category chooses for its assets ──────────────────────────────────────

answer.update(how='ok', ticks=SET_SCOPE)
assets.edit_departments(group_index('SET'))
app.processEvents()
dialog = opened[-1]
check('#121 the category dialog says it inherits, and offers no Inherit',
      'Inherited from' in ' '.join(w.text() for w in dialog.findChildren(eed.QLabel))
      and not dialog._inherit.isVisibleTo(dialog))
set_cell = group_index('SET')
check('#121 the category row shows its departments, pending',
      set_cell.data() == ', '.join(SET_SCOPE) and set_cell.data(Qt.BackgroundRole) == eew._PENDING,
      (set_cell.data(), set_cell.data(Qt.BackgroundRole)))
house = cell('SET', 'house')
tip = house.data(Qt.ToolTipRole) or ''
check('#121 its asset shows them dim, inherited from the category',
      house.data() == ', '.join(SET_SCOPE) and house.data(Qt.ForegroundRole) == eew._INHERITED
      and 'inherited from category SET' in tip and 'Leaves out blendshape, rig' in tip,
      (house.data(), tip))
check('#121 an asset of another category is untouched', cell('PROP', 'rock').data() == 'all')

# ── Assets override, several at once; Inherit; Undo ────────────────────────

select(row_of('SET', 'house'), row_of('SET', 'tree'))
answer.update(how='ok', ticks=['model'])
assets.edit_departments(cell('SET', 'house'))
app.processEvents()
check('#121 OK sets the ticks on every selected asset',
      cell('SET', 'house').data() == 'model' and cell('SET', 'tree').data() == 'model'
      and cell('SET', 'house').data(Qt.FontRole) == eew._BOLD,
      (cell('SET', 'house').data(), cell('SET', 'tree').data()))
check('#121 the dialog opened on the clicked cell, inherited from SET',
      'category SET' in ' '.join(w.text() for w in opened[-1].findChildren(eed.QLabel)))
assets.undo()
app.processEvents()
check('#121 one Undo takes both back to the category\'s',
      cell('SET', 'house').data() == ', '.join(SET_SCOPE)
      and cell('SET', 'tree').data() == ', '.join(SET_SCOPE))
assets.redo()
app.processEvents()
check('#121 Redo brings them back', cell('SET', 'tree').data() == 'model')
select(row_of('SET', 'tree'))
answer.update(how='inherit')
assets.edit_departments(cell('SET', 'tree'))
app.processEvents()
check('#121 the dialog offers Inherit on an asset with its own',
      opened[-1]._inherit.isVisibleTo(opened[-1]))
check('#121 Inherit puts the asset back to its category\'s',
      cell('SET', 'tree').data() == ', '.join(SET_SCOPE)
      and cell('SET', 'tree').data(Qt.ForegroundRole) == eew._INHERITED)
select(row_of('PROP', 'rock'))
answer.update(how='ok', ticks=list(POOL))
assets.edit_departments(cell('PROP', 'rock'))
check('#121 every one ticked where the asset inherits all changes nothing',
      not row_of('PROP', 'rock').edits)
select(row_of('PROP', 'rock'))
assets.paste_text('lookdev, model')
app.processEvents()
check('#121 pasted names reach the cell, in pool order',
      cell('PROP', 'rock').data() == ', '.join(n for n in POOL if n in ('model', 'lookdev')),
      cell('PROP', 'rock').data())

# ── Apply ──────────────────────────────────────────────────────────────────

ok = window.apply()
app.processEvents()
own = {
    uri: (config.get_own_properties(uri) or {}).get(D, 'none')
    for uri in (ASSETS / 'SET', ASSETS / 'SET' / 'house', ASSETS / 'SET' / 'tree', ASSETS / 'PROP' / 'rock')
}
check('#121 Apply writes the category\'s on the category, each override on its asset, nothing on one that inherits',
      ok and own[ASSETS / 'SET'] == SET_SCOPE and own[ASSETS / 'SET' / 'house'] == ['model']
      and own[ASSETS / 'SET' / 'tree'] == 'none'
      and own[ASSETS / 'PROP' / 'rock'] == [n for n in POOL if n in ('model', 'lookdev')], own)
check('#121 the pipeline lists those departments',
      dept.list_entity_department_names_in(config, ASSETS / 'SET' / 'tree') == SET_SCOPE
      and dept.list_entity_department_names_in(config, ASSETS / 'SET' / 'house') == ['model'])
check('#121 nothing is pending after Apply', not assets.sheet.dirty)

# ── The browser card's dialog agrees ───────────────────────────────────────

refreshed = []
resolver = SimpleNamespace(
    project_for=lambda asset_id: SimpleNamespace(store=lambda: config),
    uri_for=lambda asset_id: ASSETS / asset_id.split('/')[-2] / asset_id.split('/')[-1],
)
index = SimpleNamespace(department_versions=lambda asset_id: {})
refresh = SimpleNamespace(card=refreshed.append, detail=lambda: None)
card = browser_depts.EntityDepartmentsDialog(
    'SET/tree', resolver=resolver, index=index, refresh=refresh, invalidate_cache=lambda: None)
check('#121 the card dialog on an inheriting asset names its category and ticks its departments',
      card._source_text.startswith('Inherited from SET.')
      and [b.text() for b in card._boxes if b.isChecked()] == SET_SCOPE
      and not card._inherit_btn.isVisibleTo(card), card._source_text)
card._on_apply()
check('#121 Apply with the ticks as inherited stores nothing on the asset',
      D not in (config.get_own_properties(ASSETS / 'SET' / 'tree') or {}))
card = browser_depts.EntityDepartmentsDialog(
    'SET/tree', resolver=resolver, index=index, refresh=refresh, invalidate_cache=lambda: None)
card._on_use_all()
card._on_apply()
check('#121 Use all on an asset of a scoped category stores [], the whole pool',
      (config.get_own_properties(ASSETS / 'SET' / 'tree') or {}).get(D) == []
      and dept.list_entity_department_names_in(config, ASSETS / 'SET' / 'tree', include_generated=False) == POOL)
card = browser_depts.EntityDepartmentsDialog(
    'SET/tree', resolver=resolver, index=index, refresh=refresh, invalidate_cache=lambda: None)
check('#121 the card says the whole pool is the asset\'s own choice, and offers Inherit',
      card._source_text.startswith('Chosen on this asset') and card._inherit_btn.isVisibleTo(card),
      card._source_text)
card._on_inherit()
check('#121 the card\'s Inherit drops the asset\'s own list',
      D not in (config.get_own_properties(ASSETS / 'SET' / 'tree') or {})
      and dept.list_entity_department_names_in(config, ASSETS / 'SET' / 'tree') == SET_SCOPE)

# ── Presets ────────────────────────────────────────────────────────────────

assets.set_column_shown(es.FPS, False)
check('#121 a saved column preset keeps the Departments column',
      assets.save_preset('Scoping') and D in saved_layouts[-1]['presets']['assets']['Scoping'])
assets.set_column_shown(D, False)
preset = next(a for a in assets.header_menu().actions() if a.property('preset') == 'Scoping')
preset.trigger()
app.processEvents()
check('#121 choosing the preset shows it again',
      not assets.table.horizontalHeader().isSectionHidden(assets.columns.index(D)))

window.close()
app.processEvents()
check('no Python exception escaped into Qt', not escaped, escaped)
print('PASS' if not failures else f'FAILED: {len(failures)}')
sys.exit(1 if failures else 0)
