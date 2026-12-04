"""Headless harness for the Recover Crashed Workfile window (#123,
``tumblepipe.pipe.houdini.ui.crash_recovery_dialog``).

Remy, 2026-11-30: after a crash, getting the scene back meant copying the
path Houdini showed as it went down, opening it, and New from Current into
the department. The window lists Houdini's crash files and recovers one in
a click. A real dialog, offscreen, with the scan and the actions handed in.
Checks:

  1. the window opens before the scan is done and says it is looking
  2. once the scan is back: one row per crash file, in the order given,
     with the workfile, entity, department, time and what happened since;
     the newest row selected
  3. Recover is offered only for a crash file matched to a workfile; Open
     As Is and Show in Folder for every one
  4. Recover hands the selected row to the action and closes the window
     when it went ahead; a cancelled one (None) leaves it open
  5. Show in Folder never closes the window
  6. a scan that raises says so in the window; no crash files says so
  7. the time column: Today / Yesterday / a date

Run (no Houdini licence):

    QT_QPA_PLATFORM=offscreen python scripts/verify_crash_recovery.py
"""

from __future__ import annotations

import os
import sys
import tempfile
import threading
import time
from datetime import datetime, timedelta
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO_ROOT / 'python'))
os.environ.setdefault('QT_QPA_PLATFORM', 'offscreen')
os.environ.setdefault('TH_USER', 'tester')
if 'TH_PROJECT_PATH' not in os.environ:
    _project = Path(tempfile.mkdtemp(prefix='crash-recovery-verify-'))
    os.environ['TH_PROJECT_PATH'] = str(_project)
    os.environ['TH_CONFIG_PATH'] = str(_project / '_config')
    os.environ.setdefault('TH_PIPELINE_PATH', str(REPO_ROOT))

if os.environ.get('HFS') and hasattr(os, 'add_dll_directory'):
    os.add_dll_directory(str(Path(os.environ['HFS']) / 'bin'))

from PySide6.QtWidgets import QApplication  # noqa: E402

from tumblepipe.pipe import crash_files as cf  # noqa: E402
from tumblepipe.pipe.houdini.ui import crash_recovery_dialog as dlg  # noqa: E402
from tumblepipe.util.uri import Uri  # noqa: E402

_checks: list[tuple[str, bool, str]] = []


def check(name: str, condition: bool, detail: str = '') -> None:
    _checks.append((name, bool(condition), detail))
    print(f"  [{'PASS' if condition else 'FAIL'}] {name}" + (f' — {detail}' if detail and not condition else ''))


def pump(app: QApplication, until=None, seconds: float = 3.0) -> None:
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        app.processEvents()
        if until is not None and until():
            return
        time.sleep(0.01)


NOW = datetime(2026, 11, 30, 15, 0).timestamp()


def _row(stem: str, minutes_ago: float, matched: bool, saved_after: bool | None) -> cf.CrashRow:
    name = cf.parse_crash_name(f'crash.{stem}.remy_4242.hiplc')
    mtime = NOW - minutes_ago * 60
    crash = cf.CrashFile(Path(f'C:/temp/houdini_temp/{name.file_name}'), name, mtime)
    workfile = cf.Workfile(
        Uri.parse('entity:/assets/SET/Forest'), 'lookdev', stem.rpartition('_')[2], Path('P:/x'),
    ) if matched else None
    saved = None if saved_after is None else cf.LastSave('v0003', mtime + (60 if saved_after else -60))
    return cf.CrashRow(crash, workfile, saved)


ROWS = [
    _row('SET_Forest_lookdev_v0002', 10, True, False),
    _row('untitled', 60 * 26, False, None),
    _row('SET_Forest_lookdev_v0001', 60 * 24 * 3, True, True),
]


class Recorder:
    def __init__(self, recover_result=Path('saved.hip')):
        self.calls: list = []
        self.recover_result = recover_result

    def actions(self) -> dlg.Actions:
        return dlg.Actions(
            recover=lambda row: self._call('recover', row, self.recover_result),
            open_as_is=lambda row: self._call('open', row, row.crash.path),
            show_in_folder=lambda row: self._call('folder', row, row.crash.path),
        )

    def _call(self, what, row, result):
        self.calls.append((what, row))
        return result


def main() -> int:
    app = QApplication.instance() or QApplication(sys.argv)

    # 1-2: opens at once, then fills.
    gate = threading.Event()

    def slow_scan():
        gate.wait(5)
        return ROWS

    recorder = Recorder()
    window = dlg.CrashRecoveryDialog(
        scan=slow_scan, actions=recorder.actions(), folder='C:/temp/houdini_temp', now=lambda: NOW,
    )
    closed: list = []
    window.finished.connect(lambda *_: closed.append(True))
    window.show()
    pump(app, seconds=0.2)
    check('the window opens while the scan runs, saying it is looking',
          window.isVisible() and 'Looking for crash files' in window.status.text()
          and window.tree.topLevelItemCount() == 0,
          window.status.text())
    check('nothing can be recovered while it looks',
          not window.recover_button.isEnabled() and not window.open_button.isEnabled())
    gate.set()
    pump(app, until=lambda: window.tree.topLevelItemCount() == len(ROWS))
    texts = [
        tuple(window.tree.topLevelItem(i).text(c) for c in range(len(dlg.COLUMNS)))
        for i in range(window.tree.topLevelItemCount())
    ]
    check('one row per crash file, in the order the scan gave',
          [t[0] for t in texts] == [r.crash.name.stem for r in ROWS], str(texts))
    check('a matched row names its entity, department, time and what happened since',
          texts and texts[0] == ('SET_Forest_lookdev_v0002', 'assets/SET/Forest', 'lookdev',
                                 'Today 14:50', 'Not saved since'), str(texts[:1]))
    check('a row saved after the crash says which version',
          len(texts) == 3 and texts[2][4] == 'v0003 saved after it', str(texts[2:]))
    check('an untitled crash file says so',
          len(texts) == 3 and texts[1][4] == 'An untitled scene' and texts[1][1] == '', str(texts[1:2]))
    check('the count is shown, of the last 30 days', '3 crash files from the last 30 days' in window.status.text(),
          window.status.text())
    check('the newest row is selected', window.selected_row() is ROWS[0])

    # 3: Recover only for a matched row.
    check('Recover is offered for a matched crash file', window.recover_button.isEnabled())
    window.tree.setCurrentItem(window.tree.topLevelItem(1))
    pump(app, seconds=0.05)
    check('an unmatched crash file can be opened as is, not recovered',
          not window.recover_button.isEnabled() and window.open_button.isEnabled()
          and window.folder_button.isEnabled())

    # 5: Show in Folder keeps the window.
    window.folder_button.click()
    pump(app, seconds=0.05)
    check('Show in Folder hands over the row and keeps the window open',
          recorder.calls == [('folder', ROWS[1])] and window.isVisible())

    # 4: a cancelled recover keeps the window, a done one closes it.
    window.tree.setCurrentItem(window.tree.topLevelItem(0))
    recorder.recover_result = None
    window.recover_button.click()
    pump(app, seconds=0.05)
    check('a cancelled Recover leaves the window open',
          recorder.calls[-1] == ('recover', ROWS[0]) and window.isVisible())
    recorder.recover_result = Path('SET_Forest_lookdev_v0004.hiplc')
    window.recover_button.click()
    pump(app, seconds=0.05)
    check('Recover hands over the selected row and closes the window when done',
          recorder.calls[-1] == ('recover', ROWS[0]) and closed == [True])

    # 6: errors and nothing.
    def failing_scan():
        raise PermissionError('access denied')

    broken = dlg.CrashRecoveryDialog(
        scan=failing_scan, actions=Recorder().actions(), folder='C:/temp/houdini_temp', now=lambda: NOW,
    )
    broken.show()
    pump(app, until=lambda: 'Could not' in broken.status.text())
    check('a scan that fails says so in the window',
          'Could not read the crash files' in broken.status.text()
          and 'access denied' in broken.status.text(), broken.status.text())
    broken.close()
    empty = dlg.CrashRecoveryDialog(
        scan=lambda: [], actions=Recorder().actions(), folder='C:/temp/houdini_temp', now=lambda: NOW,
    )
    empty.show()
    pump(app, until=lambda: 'No crash files' in empty.status.text())
    check('no crash files says so, of the last 30 days, with nothing to press',
          'No crash files from the last 30 days in C:/temp/houdini_temp.' == empty.status.text()
          and not empty.open_button.isEnabled(),
          empty.status.text())
    empty.close()

    # 7: the time column.
    today = datetime.fromtimestamp(NOW)
    check('crash times read Today / Yesterday / a date',
          dlg.crashed_text((today - timedelta(hours=1)).timestamp(), NOW) == 'Today 14:00'
          and dlg.crashed_text((today - timedelta(days=1)).timestamp(), NOW) == 'Yesterday 15:00'
          and dlg.crashed_text((today - timedelta(days=4)).timestamp(), NOW) == '2026-11-26 15:00')

    pump(app, seconds=0.1)
    failed = [name for name, ok, _ in _checks if not ok]
    print()
    print('ALL OK' if not failed else f'{len(failed)} FAILED: {failed}')
    return 0 if not failed else 1


if __name__ == '__main__':
    sys.exit(main())
