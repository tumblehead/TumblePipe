"""Drive the Entity Editor's column menu and sequence Assets offscreen.

Remy's 2026-11-27 posts, #116-#118:

- **#116**: the header's column menu stays open while columns are ticked
  (a real mouse click and Space on a tick box), springs a refused untick
  back on, and closes on Esc and on Reset Columns.
- **#117**: a sequence's row has an editable Assets cell; picking assets
  for a sequence with no Root gives it one, its shots with no Root of their
  own show the list inherited (tinted until Apply), and after Apply the
  pipeline resolves it for them; changing an inherited Root's list from
  the sequence row reaches its shots.
- **#118**: Save Columns as… keeps the shown columns and their order under
  a name in the remembered layout, the menu lists it (bold when it is what
  shows), choosing it brings the columns back, Delete Column Preset drops
  it, a refused name changes nothing, and a new window lists the presets.

Runs under Houdini's bundled Python (PySide6, no licence) against its own
temp project (tests/_harness): ``tests/test_entity_editor_columns`` runs it.
Prints OK/FAIL per check, then PASS; exits 1 on any FAIL.
"""

import dataclasses
import os
import sys
from pathlib import Path

if os.environ.get('HOUDINI_BIN'):
    os.add_dll_directory(os.environ['HOUDINI_BIN'])

REPO = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(REPO / 'tests'))

import _harness  # noqa: E402,F401  (temp project, python/ on sys.path)
from _harness import reset_project  # noqa: E402

from PySide6.QtCore import QPoint, Qt  # noqa: E402
from PySide6.QtTest import QTest  # noqa: E402
from PySide6.QtWidgets import QApplication, QMessageBox  # noqa: E402

from tumblepipe.api import default_client  # noqa: E402
from tumblepipe.config import entity_sheet as es  # noqa: E402
from tumblepipe.config import scene as scene_config  # noqa: E402
from tumblepipe.util.uri import Uri  # noqa: E402

app = QApplication.instance() or QApplication(sys.argv)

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


# ── A project ──────────────────────────────────────────────────────────────

reset_project()
config = default_client().config
SHOTS, ASSETS = es.SHOTS_URI, es.ASSETS_URI
config.set_own_properties(SHOTS, {**(config.get_own_properties(SHOTS) or {}), 'frame_start': 1001, 'frame_end': 1100})
for category, names in (('PROP', ('tree', 'rock')), ('VEH', ('car',))):
    if config.get_own_properties(ASSETS / category) is None:
        config.add_entity(ASSETS / category, {})
    for name in names:
        config.add_entity(ASSETS / category / name, {'name': name})
config.add_entity(Uri.parse('scenes:/forest'), {'assets': [
    {'asset': 'entity:/assets/PROP/tree', 'instances': 3, 'channel': 'default'},
]})
config.add_entity(Uri.parse('scenes:/town'), {'assets': [
    {'asset': 'entity:/assets/VEH/car', 'instances': 1, 'channel': 'default'},
]})
config.add_entity(SHOTS / 'sq010', {'scene': 'scenes:/forest'})
config.add_entity(SHOTS / 'sq010' / 'SH010', {'scene': 'scenes:/town'})
config.add_entity(SHOTS / 'sq010' / 'SH020', {})
config.add_entity(SHOTS / 'sq020', {})
config.add_entity(SHOTS / 'sq020' / 'SH010', {})

saved_layouts = []
source = ee.EntityEditorSource(
    project='verify', config=config,
    retire=lambda uri: None, rename=lambda uri, name: None,
    rename_blocker=lambda uri: '', on_applied=lambda: None,
    load_layout=dict, save_layout=lambda data: saved_layouts.append(data),
)
window = ee.EntityEditorWindow(source, kind='shots')
window.show()
app.processEvents()
shots = window.panes['shots']
header = shots.table.horizontalHeader()


def hidden_col(name: str) -> bool:
    return header.isSectionHidden(shots.columns.index(name))


def tick(menu, name):
    return next(a for a in menu.actions() if a.data() == name)


def by_text(menu, text):
    return next(a for a in menu.actions() if a.text() == text)


# ── #116: the column menu stays open while ticking ─────────────────────────

menu = shots.header_menu()
menu.popup(QPoint(40, 40))
app.processEvents()
fps = tick(menu, es.FPS)
QTest.mouseClick(menu, Qt.LeftButton, Qt.NoModifier, menu.actionGeometry(fps).center())
app.processEvents()
check('#116 a click on a tick hides the column and leaves the menu open',
      menu.isVisible() and hidden_col(es.FPS) and not fps.isChecked(),
      (menu.isVisible(), hidden_col(es.FPS), fps.isChecked()))
roll = tick(menu, es.ROLL_START)
QTest.mouseClick(menu, Qt.LeftButton, Qt.NoModifier, menu.actionGeometry(roll).center())
app.processEvents()
check('#116 a second tick in the same menu hides that one too',
      menu.isVisible() and hidden_col(es.ROLL_START) and hidden_col(es.FPS))
menu.setActiveAction(fps)
QTest.keyClick(menu, Qt.Key_Space)
app.processEvents()
check('#116 Space on a tick shows the column again, menu still open',
      menu.isVisible() and not hidden_col(es.FPS) and fps.isChecked())
check('#116 the ticks were remembered as they went',
      es.ROLL_START in saved_layouts[-1]['columns']['shots']['hidden']
      and es.FPS not in saved_layouts[-1]['columns']['shots']['hidden'], saved_layouts[-1:])
QTest.keyClick(menu, Qt.Key_Escape)
app.processEvents()
check('#116 Esc closes it', not menu.isVisible())

# Every column but one hidden: unticking the last is refused, and its box
# springs back on while the menu stays.
others = [c for c in shots.columns if c not in shots.locked_columns]
shots.set_column_layout(list(shots.columns), set(others[1:]))
menu = shots.header_menu()
menu.popup(QPoint(40, 40))
app.processEvents()
last = tick(menu, others[0])
QTest.mouseClick(menu, Qt.LeftButton, Qt.NoModifier, menu.actionGeometry(last).center())
app.processEvents()
check('#116 a refused untick springs back on, the menu open',
      menu.isVisible() and last.isChecked() and not hidden_col(others[0]))
reset = by_text(menu, 'Reset Columns')
QTest.mouseClick(menu, Qt.LeftButton, Qt.NoModifier, menu.actionGeometry(reset).center())
app.processEvents()
check('#116 Reset Columns closes the menu and shows every column',
      not menu.isVisible() and shots.column_layout() == (list(shots.columns), set()))
check('#116 only enabled tick boxes keep a menu open',
      eew.keeps_menu_open(fps) and not eew.keeps_menu_open(reset)
      and not eew.keeps_menu_open(tick(shots.header_menu(), es.GROUP)))


# ── #117: a sequence picks assets the way a shot does ──────────────────────

def group_index(group, column):
    for row in range(shots.proxy.rowCount()):
        index = shots.proxy.index(row, shots.columns.index(column))
        if shots._row_id(index) == es.GroupKey(group):
            return index
    raise LookupError(group)


def shot_index(group, name, column):
    row = next(r for r in shots.sheet.rows if r.group == group and r.name == name)
    return shots.index_of(row.id, column)


sq020 = group_index('sq020', es.ASSETS)
check('#117 a sequence row\'s Assets cell is editable',
      bool(sq020.flags() & Qt.ItemIsEditable))
check('#117 a sequence with no Root says a pick gives it one',
      sq020.data() == '' and 'Double-click to pick' in (sq020.data(Qt.ToolTipRole) or ''),
      sq020.data(Qt.ToolTipRole))
dialog = eed.RootAssetsDialog(shots, es.GroupKey('sq020'))
check('#117 the dialog offers the sequence its own Root, named after it',
      dialog._own.text() == 'Give sequence sq020 its own Root'
      and dialog._own_name.text() == 'sq020' and dialog._change is None,
      (dialog._own.text(), dialog._own_name.text()))
dialog.picker.set_checked('entity:/assets/PROP/rock', True, 2)
dialog._on_own()
shots.apply_assets_action(es.GroupKey('sq020'), dialog.action)
app.processEvents()
sq020 = group_index('sq020', es.ASSETS)
inherit = shot_index('sq020', 'SH010', es.ASSETS)
check('#117 the sequence row shows the picked assets, tinted until Apply',
      sq020.data() == 'PROP/rock ×2' and sq020.data(Qt.BackgroundRole) == eew._PENDING,
      sq020.data())
check('#117 its shot with no Root shows them, tinted, from the sequence',
      inherit.data() == 'PROP/rock ×2' and inherit.data(Qt.BackgroundRole) == eew._PENDING
      and 'Inherited from sequence sq020' in (inherit.data(Qt.ToolTipRole) or ''),
      (inherit.data(), inherit.data(Qt.ToolTipRole)))
shots.undo()
app.processEvents()
check('#117 one undo takes the pick back', group_index('sq020', es.ASSETS).data() == ''
      and es.ROOT not in shots.sheet.group_own('sq020'))
shots.redo()
app.processEvents()

# sq010's Root (forest) changed from its row: SH020 inherits it, SH010
# keeps its own Root (town).
dialog = eed.RootAssetsDialog(shots, es.GroupKey('sq010'))
check('#117 a sequence with a Root changes that Root',
      dialog._change is not None and dialog._change.text() == 'Change Root forest'
      and 'SH020' not in dialog.findChild(eed.QLabel).text(),
      dialog.findChild(eed.QLabel).text())
dialog.picker.set_checked('entity:/assets/VEH/car', True, 1)
dialog._on_change()
shots.apply_assets_action(es.GroupKey('sq010'), dialog.action)
app.processEvents()
sh020 = shot_index('sq010', 'SH020', es.ASSETS)
sh010 = shot_index('sq010', 'SH010', es.ASSETS)
check('#117 the shot inheriting the sequence\'s Root shows the change; one with its own does not',
      'VEH/car' in sh020.data() and 'PROP/tree' in sh020.data() and sh010.data() == 'VEH/car',
      (sh020.data(), sh010.data()))
ok = window.apply()
app.processEvents()
ref, origin = scene_config.get_inherited_scene_ref(SHOTS / 'sq020' / 'SH010')
given = scene_config.get_scene_by_uri(ref) if ref is not None else None
check('#117 after Apply the sequence\'s new Root reaches its shot in the pipeline',
      ok and ref == Uri.parse('scenes:/sq020') and origin == SHOTS / 'sq020'
      and given is not None and [(e.asset, e.instances) for e in given.assets]
      == [('entity:/assets/PROP/rock', 2)], (ok, ref, origin, given))
forest = scene_config.get_scene_by_uri(Uri.parse('scenes:/forest'))
check('#117 and the changed Root holds the ticked list',
      sorted(e.asset for e in forest.assets) == ['entity:/assets/PROP/tree', 'entity:/assets/VEH/car'])


# ── #118: saved column presets ─────────────────────────────────────────────

shots.set_column_shown(es.ROLL_START, False)
shots.set_column_shown(es.ROLL_END, False)
fps_col = shots.columns.index(es.FPS)
header.moveSection(header.visualIndex(fps_col), 2)
app.processEvents()
arranged = shots.column_layout()
check('#118 a refused name saves nothing', not shots.save_preset('   ')
      and 'presets' not in saved_layouts[-1])
check('#118 Save Columns as keeps the shown columns in order',
      shots.save_preset('  My   Lighting ')
      and saved_layouts[-1]['presets']['shots']['My Lighting'][0] == es.FPS
      and es.ROLL_START not in saved_layouts[-1]['presets']['shots']['My Lighting']
      and es.NAME not in saved_layouts[-1]['presets']['shots']['My Lighting'],
      saved_layouts[-1].get('presets'))
menu = shots.header_menu()
preset = next((a for a in menu.actions() if a.property('preset') == 'My Lighting'), None)
check('#118 the menu lists the preset, bold while it is what shows',
      preset is not None and preset.font().bold())
shots.reset_columns()
app.processEvents()
menu = shots.header_menu()
preset = next(a for a in menu.actions() if a.property('preset') == 'My Lighting')
check('#118 not bold once the columns differ', not preset.font().bold())
preset.trigger()
app.processEvents()
check('#118 choosing the preset brings its columns back, in order',
      shots.column_layout()[1] == arranged[1]
      and [c for c in shots.column_layout()[0] if c not in arranged[1]]
      == [c for c in arranged[0] if c not in arranged[1]],
      (shots.column_layout(), arranged))
check('#118 and Reset Columns stays in the menu', by_text(menu, 'Reset Columns') is not None)
second = ee.EntityEditorWindow(dataclasses.replace(
    source, load_layout=lambda: saved_layouts[-1]), kind='shots')
check('#118 a new window lists the presets',
      second.panes['shots'].preset_names() == ['My Lighting']
      and second.panes['assets'].preset_names() == [])
second.close()
menu = shots.header_menu()
delete = next(a for a in menu.actions() if a.text() == 'Delete Column Preset')
entry = next(a for a in delete.menu().actions() if a.property('delete_preset') == 'My Lighting')
entry.trigger()
app.processEvents()
menu = shots.header_menu()
delete = next(a for a in menu.actions() if a.text() == 'Delete Column Preset')
check('#118 Delete Column Preset drops it; the columns stay as they are',
      shots.preset_names() == [] and not delete.isEnabled()
      and saved_layouts[-1]['presets']['shots'] == {}
      and shots.column_layout()[1] == arranged[1])

window.close()
app.processEvents()
check('no Python exception escaped into Qt', not escaped, escaped)
print('PASS' if not failures else f'FAILED: {len(failures)}')
sys.exit(1 if failures else 0)
