"""Headless harness for the Farm Manager window (``tumblepipe.farm.manager.window``).

Drives a real ManagerWindow against a made-up local queue (in a temp
``TH_LOCAL_FARM_DIR``) and, when this machine has a Deadline Client, the
real farm (read only: no farm command is sent). Checks:

  1. local batches list as batch rows with their jobs under them, with the
     job states the queue derives (completed / failed / pending / rendering)
  2. selecting a job lists its tasks; the failed task is picked and its log
     is shown, and lines appended to a rendering task's log are followed
  3. Suspend / Retry failed / Remove on local jobs write the control requests
     the runner applies (the runner start is stubbed out)
  4. the filters: "Show: Render farm" hides the local rows
  5. with Deadline: farm jobs arrive off the GUI thread and list as Farm rows
  6. Clean up, against a fake farm (Deadline's job list and delete are
     replaced, and any real deadlinecommand call fails the check): the menu
     counts each kind's batches, a live batch is never offered, a "No" does
     nothing, a "Yes" removes local batches with a request and deletes farm
     ones in one call, and a farm batch requeued while the question was
     open is left alone
  7. a failed batch still working says both
  8. preview frames ready: the notice, Open in player (#75)
  9. Preview in Cinedex (#85): the job menu offers it after Open output
     folder, enabled for a render/denoise/composite/slapcomp job with frames
     and greyed out with a reason otherwise (an mp4, no frames yet); a batch
     row opens its best frames (full before partial: a full render over a
     partial slapcomp; then composite over denoise over render); it starts Cinedex on
     the folder under Open output folder's; a failed launch is a message box
 10. Priority (Remy, 2026-11-20), against a fake farm: the column (a
     batch reads low–high), only a farm row's Priority cell edits (a spin
     box), an untouched editor sends nothing, an edit sets a batch's jobs in
     one call and the next read shows it, Set priority lists the presets
     then Other… and leaves local jobs out, a refusal is a message box
 11. closing a window showing This machine raises nothing from its slots
     (the teardown's emptied Show combo once asked the shut-down executor)
 12. every result a background call hands back, done or failed, calls the
     window methods and leaves the state data/farm_manager_dispatch.json
     records (``--record-dispatch`` rewrites it)
 13. the layout (#145): a toggle per panel (Details, Tasks and Log shown,
     Workers folded at first), the tasks-and-log row gone when both are
     hidden, the filters folded under a Filters button that counts the
     ones away from their defaults, Reset filters, and both remembered in
     the prefs file for the next window
 14. Ctrl+O (#146): Open output folder is one action with Deadline's key,
     on the job and task menus with the key shown, greyed without an
     output, and the key opens the selected job's output folder
 15. workers (#144), against a fake farm: the Workers panel lists the
     farm's workers (state, job, task, pools, groups); a job's details say
     which workers may take it; Workers… is greyed with why for this
     machine's jobs; the dialog ticks partly where jobs differ and refuses
     to leave a job no worker; OK sends one SetJobMachineLimitListedSlaves
     per resulting list and checks the farm took it
 16. Houdini's UI scale (live check 2026-12-04, HOUDINI_UISCALE=200): at
     the theme's UI_SCALE 1, 1.5 and 2 the task, Progress and details
     columns are scaled, the pane headers fit Open log file, the window
     opens at its default size scaled on a large screen with no job action
     narrower than its text, and a small screen holds the size to itself

Run (no Houdini licence: Houdini's bundled Python, not hython; see
``headless-qt-verify`` in the repo notes):

    QT_QPA_PLATFORM=offscreen "$HFS/python313/python.exe" scripts/verify_farm_manager.py [shot.png | --record-dispatch]
"""

from __future__ import annotations

import json
import os
import shutil
import sys
import tempfile
import time
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO_ROOT / 'python'))

TEMP = Path(tempfile.mkdtemp(prefix='farm-manager-verify-'))
os.environ['TH_LOCAL_FARM_DIR'] = str(TEMP / 'local_farm')
os.environ.setdefault('TH_USER', 'tester')
# The window remembers its panels and filters in the prefs file (#145):
# a temp one, never the artist's.
os.environ['HOUDINI_USER_PREF_DIR'] = str(TEMP / 'prefs')

# Houdini's Qt DLLs live in $HFS/bin, which Python does not search on PATH.
if os.environ.get('HFS') and hasattr(os, 'add_dll_directory'):
    os.add_dll_directory(str(Path(os.environ['HFS']) / 'bin'))

from PySide6.QtGui import QColor  # noqa: E402
from PySide6.QtWidgets import QApplication  # noqa: E402

from tumblepipe.farm.local import queue, runner  # noqa: E402
from tumblepipe.farm.manager import rows  # noqa: E402

_checks: list[tuple[str, bool, str]] = []


def check(name: str, condition: bool, detail: str = '') -> None:
    _checks.append((name, bool(condition), detail))
    print(f"  [{'PASS' if condition else 'FAIL'}] {name}" + (f' — {detail}' if detail and not condition else ''))


def make_batch(
    root: Path, name: str, statuses: list[list[str]], deps: list[list[int]],
    overrides: list[dict] | None = None,
    ) -> Path:
    jobs = [
        {'index': i, 'name': f'job {i}', 'deps': deps[i],
         'tasks': [[1001 + 10 * t, 1010 + 10 * t] for t in range(len(tasks))],
         'package': 'tumblepipe@1.0.0', 'script': 'python/x.py', 'arguments': 'ctx.json',
         'data_dir': 'J:/jobs/x/data', 'env_file': None, 'manifest': 'J:/jobs/x/00_hpm.toml',
         'timeout': 0, 'outputs': [str(TEMP / 'out' / 'receipt.json')],
         **(overrides[i] if overrides else {})}
        for i, tasks in enumerate(statuses)
    ]
    batch = {
        'version': queue.BATCH_VERSION, 'id': queue.new_batch_id(), 'name': name,
        'user': 'tester', 'machine': 'here', 'submitted': queue.now(),
        'job_dir': str(TEMP / 'jobs' / 'x'), 'jobs': jobs,
    }
    folder = queue.add_batch(root, batch)
    state = queue.initial_state(batch)
    for i, tasks in enumerate(statuses):
        for t, status in enumerate(tasks):
            state['jobs'][str(i)]['tasks'][t].update(
                status=status, started=queue.now() if status != queue.QUEUED else None,
                progress=40 if status == queue.RENDERING else 0,
                error='Task failed with return code: 1' if status == queue.FAILED else None,
            )
            if status != queue.QUEUED:
                queue.log_path(folder, i, t).write_text(f'log of job {i} task {t}\n', encoding='utf-8')
    queue.write_state(folder, state)
    time.sleep(1.1)  # Batch ids sort by the second.
    return folder


def pump(app: QApplication, seconds: float) -> None:
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        app.processEvents()
        time.sleep(0.02)


def farm_doc(job_id: str, batch: str, stat: int, submitted: str, entity: str, project: str, **chunks) -> dict:
    """A Deadline ``-Json GetJobs`` job document, stamped with ``project`` and ``entity``."""
    from tumblepipe.farm import stamp
    return {
        '_id': job_id, 'Stat': stat, 'Date': submitted, 'Errs': 0,
        'CompletedChunks': chunks.pop('CompletedChunks', 1 if stat == 3 else 0), **chunks,
        'Props': {
            'Name': job_id, 'Batch': batch, 'User': 'tester', 'Tasks': 1,
            'ExDic': stamp.stamp(project, entity),
        },
    }


def verify_cleanup(app: QApplication, win, root: Path, project: str, done: Path, live: Path) -> None:
    from PySide6.QtWidgets import QMessageBox
    from tumblepipe.farm.manager import deadline_jobs, rows
    from tumblepipe.farm.manager import window as manager_window

    sh010, sh020 = 'entity:/shots/sq010/sh010', 'entity:/shots/sq010/sh020'
    older = f'{project} render {sh010} tester 2026/11/01 10:00:00'
    newer = f'{project} render {sh010} tester 2026/11/02 10:00:00'
    failed = f'{project} playblast {sh020} tester 2026/11/02 11:00:00'
    rendering = f'{project} publish {sh020} tester 2026/11/02 12:00:00'
    requeued = f'{project} render {sh020} tester 2026/11/02 13:00:00'
    docs = [
        farm_doc('a1', older, 3, '2026-11-01T10:00:00.000+01:00', sh010, project),
        farm_doc('a2', older, 3, '2026-11-01T10:00:00.000+01:00', sh010, project),
        farm_doc('b1', newer, 3, '2026-11-02T10:00:00.000+01:00', sh010, project),
        farm_doc('c1', failed, 4, '2026-11-02T11:00:00.000+01:00', sh020, project, FailedChunks=1),
        farm_doc('c2', failed, 3, '2026-11-02T11:00:00.000+01:00', sh020, project),
        farm_doc('d1', rendering, 4, '2026-11-02T12:00:00.000+01:00', sh020, project, RenderingChunks=1),
        farm_doc('d2', rendering, 3, '2026-11-02T12:00:00.000+01:00', sh020, project),
        farm_doc('e1', requeued, 3, '2026-11-02T13:00:00.000+01:00', sh020, project),
    ]
    deleted: list[list[str]] = []
    live_calls: list = []
    requeue = {'now': False}

    def fetch_jobs():
        out = []
        for doc in docs:
            if any(doc['_id'] in ids for ids in deleted):
                continue
            if requeue['now'] and doc['_id'] == 'e1':
                doc = dict(doc, Stat=1, QueuedChunks=1, CompletedChunks=0)
            out.append(rows.farm_job_row(doc))
        return out

    def control(command, ids):
        deleted.append(list(ids)) if command == 'delete' else live_calls.append((command, ids))
        return ''

    def no_real_deadline(*args, **kwargs):
        live_calls.append(args)
        raise AssertionError('the clean-up check reached for the real deadlinecommand')

    # Let a real (read-only) farm read still under way from step 5 land
    # first, and select nothing, so no farm job's tasks are read from here on.
    win._jobs.clearSelection()
    deadline = time.monotonic() + 60
    while win._futures and time.monotonic() < deadline:
        pump(app, 0.1)
    saved = (deadline_jobs.fetch_jobs, deadline_jobs.fetch_tasks, deadline_jobs.control,
             deadline_jobs._command, QMessageBox.question)
    deadline_jobs.fetch_jobs, deadline_jobs.control = fetch_jobs, control
    deadline_jobs.fetch_tasks = lambda job_id: []
    deadline_jobs._command = no_real_deadline
    asked: list[str] = []
    answer = {'value': QMessageBox.No}

    def question(parent, title, text, *args, **kwargs):
        asked.append(text)
        requeue['now'] = requeue.get('on_ask', False)
        return answer['value']

    QMessageBox.question = staticmethod(question)
    try:
        win._mine.setChecked(True)
        win._this_project.setChecked(True)
        win._hide_finished.setChecked(True)
        win._farm_available, win._farm_error, win._farm_loading = True, None, False
        win._farm_rows = []
        win._refresh_farm()
        deadline = time.monotonic() + 10
        while not win._farm_rows and time.monotonic() < deadline:
            pump(app, 0.1)
        check('the fake farm lists', len(win._farm_rows) == len(docs), str(len(win._farm_rows)))
        completed = make_batch(root, f'{project} render sh030 tester', [[queue.COMPLETED]], [[]])
        win._refresh_local()

        win._update_cleanup_menu()
        counts = {kind: len(win._cleanup_candidates(kind)) for kind, _l, _t in manager_window.CLEANUP_ITEMS}
        # Local: done (a failed job), completed, live (rendering). Farm: older
        # and newer (completed, same work), failed, rendering (a job still
        # rendering), requeued (completed, for now).
        check('Remove completed counts the completed batches (Hide finished does not hide them from it)',
              counts['completed'] == 4, str(counts))
        check('Remove failed counts the failed ones, never the batch still rendering',
              counts['failed'] == 2, str(counts))
        check('Remove completed and failed counts both', counts['finished'] == 6, str(counts))
        check('Remove superseded counts only the older run of the same work', counts['superseded'] == 1, str(counts))
        action = win._cleanup_actions['completed']
        check('the menu item says how many batches', action.text() == 'Remove completed (4 batches)', action.text())
        offered = {r.key for kind in counts for r in win._cleanup_candidates(kind)}
        check('a batch with a job not ended is never offered',
              f'local:{live.name}' not in offered and f'farm:{rendering}' not in offered, str(offered))

        win._search.setText('nothing matches this')
        pump(app, 0.1)
        win._update_cleanup_menu()
        check('the search filter narrows it (an item with nothing is greyed)',
              not win._cleanup_actions['completed'].isEnabled())
        win._search.setText('')
        pump(app, 0.1)

        win._clean_up('finished')
        check('it asks first, naming the batches on both sides',
              len(asked) == 1 and 'Deleted from the Deadline farm:' in asked[-1]
              and "Taken off this machine's list:" in asked[-1] and 'SQ010/SH010' in asked[-1].upper(),
              asked[-1] if asked else '')
        check('a "No" removes nothing',
              not deleted and not any(d['command'] == 'remove'
                                      for f in (done, completed, live) for _p, d in queue.pending_requests(f)))

        answer['value'] = QMessageBox.Yes
        win._clean_up('superseded')
        deadline = time.monotonic() + 10
        while not deleted and time.monotonic() < deadline:
            pump(app, 0.1)
        check('Remove superseded deletes the older run only, whole',
              deleted == [['a1', 'a2']], str(deleted))
        # The window reads the farm again once the delete is answered.
        deadline = time.monotonic() + 10
        while any(r.id == 'a1' for r in win._farm_rows) and time.monotonic() < deadline:
            pump(app, 0.1)

        requeue['on_ask'] = True  # e1 is requeued while the next question is open
        before = len(deleted)
        win._clean_up('finished')
        deadline = time.monotonic() + 10
        while len(deleted) == before and time.monotonic() < deadline:
            pump(app, 0.1)
        pump(app, 0.3)
        farm_ids = sorted(i for ids in deleted[before:] for i in ids)
        check('the rest is deleted in one call, the requeued batch left alone',
              len(deleted) == before + 1 and farm_ids == ['b1', 'c1', 'c2'], str(deleted))
        removed = {f.name for f in (done, completed, live)
                   if any(d['command'] == 'remove' for _p, d in queue.pending_requests(f))}
        check('local finished batches get a remove request, the live one none',
              removed == {done.name, completed.name}, str(removed))
        message = win._message.text()
        check('the footer says what went and what was left',
              'deleted from the farm' in message and '1 left' in message, message)
        check('nothing reached the real Deadline', not live_calls, str(live_calls))
    finally:
        (deadline_jobs.fetch_jobs, deadline_jobs.fetch_tasks, deadline_jobs.control,
         deadline_jobs._command, QMessageBox.question) = saved


def verify_preview_notice(app: QApplication, win, root: Path, project: str) -> None:
    """A local preview's frames get done (the runner records them): the band
    shows, the notify job is tinted, Show job finds it through Hide finished,
    Open folder opens the frames' folder, Dismiss closes the band; a preview
    ready before a window opened is not news to it."""
    from tumblepipe.farm.local import previews
    from tumblepipe.farm.manager import window as mw

    frames_dir = TEMP / 'renders' / 'sh040' / 'v0003' / 'beauty'
    frames_dir.mkdir(parents=True)
    folder = make_batch(
        root, f'{project} render entity:/shots/sq010/sh040 tester',
        [[queue.COMPLETED], [queue.COMPLETED], [queue.QUEUED]], [[], [0], [0]],
    )
    batch_id = f'local:{folder.name}'
    win._mine.setChecked(False)
    win._this_project.setChecked(False)
    win._hide_finished.setChecked(True)
    win._refresh_local()
    pump(app, 0.3)
    check('no notice before the runner records a preview', not win._notice.isVisible())

    batch = queue.read_batch(folder)
    state = queue.read_state(folder, batch)
    preview = previews.Preview(
        'entity:/shots/sq010/sh040', 'denoise', 'v0003',
        str(frames_dir / 'beauty.####.exr').replace('\\', '/'), (1001, 1050, 1100),
    )
    previews.record(state, 1, preview, queue.now(), notified=True)
    queue.write_state(folder, state)
    win._refresh_local()
    pump(app, 1.2)
    text = win._notice_label.text()
    check('the notice shows, non-modal, above the jobs', win._notice.isVisible() and not win.isModal())
    check('it says preview frames ready, shot, department, version and count',
          'Preview frames ready' in text and 'sq010/sh040 denoise v0003: 3 frames' in text, text)
    check("it is the notify job's notice", [r.id for r in win.preview_notices()] == [f'{batch_id}/1'])
    check('the job is tinted', win.is_highlighted(f'{batch_id}/1'))
    check('Hide finished keeps the completed notify job out of the list', f'{batch_id}/1' not in win._job_items)
    if len(sys.argv) > 1:
        shot = Path(sys.argv[1])
        shot = shot.with_name(f'{shot.stem}_notice{shot.suffix}')
        win.resize(1500, 900)
        pump(app, 0.5)
        win.grab().save(str(shot))
        print(f'  screenshot of the notice: {shot}')

    opened = []
    saved = mw.desktop.open_in_file_browser
    mw.desktop.open_in_file_browser = lambda path: opened.append(Path(path))
    try:
        win._notice_open.click()
    finally:
        mw.desktop.open_in_file_browser = saved
    check('Open folder opens the frames\' folder', opened == [frames_dir], str(opened))

    from tumblepipe.pipe import review_playlist
    started = []
    saved = (review_playlist.find_player, review_playlist.project_ocio, review_playlist._start)
    review_playlist.find_player = lambda: Path('cinedex')
    review_playlist.project_ocio = lambda: 'config.ocio'
    review_playlist._start = lambda player, argv: started.append(argv)
    try:
        check('Open in player is offered for a local batch', win._notice_play.isEnabled())
        win._notice_play.click()
    finally:
        (review_playlist.find_player, review_playlist.project_ocio, review_playlist._start) = saved
    check('Open in player starts Cinedex on the batch folder (--frames)',
          started == [['cinedex', '--ocio', 'config.ocio', '--frames', str(folder)]], str(started))
    started.clear()
    review_playlist.find_player = lambda: Path('cinedex')
    review_playlist.project_ocio = lambda: 'config.ocio'
    review_playlist._start = lambda player, argv: started.append(argv)
    os.environ['TH_PROJECT_PATH'] = 'P:/show'
    try:
        win._notice_play.click()
    finally:
        os.environ.pop('TH_PROJECT_PATH', None)
        (review_playlist.find_player, review_playlist.project_ocio, review_playlist._start) = saved
    check('with a current project it opens the frames beside its cut (--project)',
          started == [['cinedex', '--project', 'P:/show', '--ocio', 'config.ocio', '--frames', str(folder)]], str(started))

    win._notice_show.click()
    pump(app, 0.3)
    item = win._job_items.get(f'{batch_id}/1')
    check('Show job brings it back and selects it',
          item is not None and item.isSelected() and not win._hide_finished.isChecked())
    check('selecting the job takes the tint off', not win.is_highlighted(f'{batch_id}/1'))
    check('the tinted cells are plain again',
          item is not None and item.background(mw.NAME).style() == mw.Qt.NoBrush)
    win._notice_dismiss.click()
    pump(app, 0.2)
    check('Dismiss closes the notice', not win._notice.isVisible() and not win.preview_notices())
    win._refresh_local()
    pump(app, 0.3)
    check('a preview is announced once', not win._notice.isVisible())

    other = mw.ManagerWindow()
    other.show()
    pump(app, 1.2)
    check('a preview ready before the window opened is not announced',
          not other.preview_notices() and not other._notice.isVisible())
    other.close()
    pump(app, 0.2)


def verify_preview_in_cinedex(app: QApplication, win, root: Path, project: str) -> None:
    """Right-click a job ▸ Preview in Cinedex (#85)."""
    from PySide6.QtCore import QPoint
    from tumblepipe.farm.manager import frames_preview
    from tumblepipe.farm.manager import window as mw
    from tumblepipe.pipe import review_playlist

    shot = TEMP / 'render' / 'shots' / 'sq010' / 'sh050'
    render_v = shot / 'render' / 'main' / 'v0002'
    denoise_v = shot / 'denoise' / 'main' / 'v0002'
    slap_v = shot / 'render' / 'slapcomp' / 'v0001'
    partial_slap_v = shot / 'render' / 'slapcomp' / 'v0003'
    comp_v = shot / 'composite' / 'comp' / 'v0001'  # a merged comp: frames in the version folder
    partial_slap_v.mkdir(parents=True)
    (partial_slap_v / 'sh050_slapcomp_v0003.1001.exr').write_bytes(b'')
    (render_v / 'beauty').mkdir(parents=True)
    for frame in (1001, 1050, 1100):
        (render_v / 'beauty' / f'sh050_main_beauty_v0002.{frame}.exr').write_bytes(b'')
    (render_v / 'sh050_main_v0002.1001.json').write_bytes(b'{}')
    denoise_v.mkdir(parents=True)
    workers = 'python/tumblepipe/farm/workers'
    jobs = [
        ('partial render main v0002', 'render', render_v / 'sh050_main_v0002.####.json'),
        ('full render main v0002', 'render', render_v / 'sh050_main_v0002.####.json'),
        ('full denoise main v0002', 'denoise', denoise_v / 'sh050_main_v0002.####.json'),
        ('mp4 layer render main v0002', 'mp4', shot / 'playblast' / 'sh050_main_v0002.mp4'),
        ('slapcomp render v0001', 'slapcomp', slap_v / 'sh050_slapcomp_v0001.####.exr'),
        ('publish render', 'publish', shot / 'publish'),
        ('partial slapcomp render v0003', 'slapcomp', partial_slap_v / 'sh050_slapcomp_v0003.####.exr'),
        ('full composite v0001', 'composite', comp_v / 'sh050_comp_v0001.####.json'),
    ]
    folder = make_batch(
        root, f'{project} render entity:/shots/sq010/sh050 tester',
        [[queue.COMPLETED]] * len(jobs), [[]] * len(jobs),
        [{'name': name, 'script': f'{workers}/{kind}.py', 'outputs': [str(out)], 'frames': '1001-1010'}
         for name, kind, out in jobs],
    )
    batch_id = f'local:{folder.name}'
    win._mine.setChecked(False)
    win._this_project.setChecked(False)
    win._hide_finished.setChecked(False)
    win._search.setText('')
    win._refresh_local()
    deadline = time.monotonic() + 10
    while f'{batch_id}/{len(jobs) - 1}' not in win._job_items and time.monotonic() < deadline:
        pump(app, 0.3)

    menus = []

    class Menu(mw.QMenu):
        """A job menu that is kept, not shown (exec would block offscreen)."""
        def exec(self, *args):
            menus.append(self)

    saved_menu = mw.QMenu
    mw.QMenu = Menu

    def menu_for(*keys):
        win._jobs.clearSelection()
        for key in keys:
            item = win._batch_items.get(key) or win._job_items.get(key)
            item.setSelected(True)
        pump(app, 0.1)
        menus.clear()
        win._on_job_menu(QPoint(0, 0))
        menu = menus[-1]
        actions = [a for a in menu.actions() if not a.isSeparator()]
        texts = [a.text() for a in actions]
        preview = next((a for a in actions if a.text() == frames_preview.LABEL), None)
        return texts, preview

    started = []
    saved = (review_playlist.find_player, review_playlist.project_ocio, review_playlist._start)
    saved_fps = frames_preview.row_fps
    frames_preview.row_fps = lambda row: 25  # the shot's fps, as the project config would say
    review_playlist.find_player = lambda: Path('cinedex')
    review_playlist.project_ocio = lambda: 'config.ocio'
    review_playlist._start = lambda player, argv: started.append(argv)
    try:
        texts, preview = menu_for(f'{batch_id}/1')
        check('the job menu has Preview in Cinedex right after Open output folder',
              frames_preview.LABEL in texts
              and texts.index(frames_preview.LABEL) == texts.index('Open output folder') + 1, str(texts))
        check('a full render with frames: enabled', preview is not None and preview.isEnabled())
        check('the menu shows tooltips', menus[-1].toolTipsVisible())
        opened = []
        saved_open = mw.desktop.open_in_file_browser
        mw.desktop.open_in_file_browser = lambda path: opened.append(Path(path))
        try:
            win._on_open_output()
        finally:
            mw.desktop.open_in_file_browser = saved_open
        preview.trigger()
        check('it starts Cinedex on the beauty frames, under the folder Open output folder opens, '
              "at the shot's fps, expecting the job's frames",
              started == [['cinedex', '--ocio', 'config.ocio', '--frames', str(render_v / 'beauty'),
                           '--fps', '25', '--expect', '1001-1010']]
              and opened == [render_v], f'{started} / {opened}')

        _, preview = menu_for(f'{batch_id}/3')
        check('an mp4 job: disabled, the tooltip says why',
              preview is not None and not preview.isEnabled() and 'movie' in preview.toolTip(), preview.toolTip())
        _, preview = menu_for(f'{batch_id}/2')
        check('a denoise with no frames yet: disabled, the tooltip says why',
              preview is not None and not preview.isEnabled() and 'No frames' in preview.toolTip(), preview.toolTip())
        _, preview = menu_for(f'{batch_id}/4')
        check('a slapcomp whose folder is not there: disabled',
              preview is not None and not preview.isEnabled() and 'not there' in preview.toolTip(), preview.toolTip())
        _, preview = menu_for(f'{batch_id}/5')
        check('a publish job: disabled', preview is not None and not preview.isEnabled(), preview.toolTip())
        _, preview = menu_for(f'{batch_id}/6')
        check('a partial slapcomp with frames: enabled', preview is not None and preview.isEnabled(), preview.toolTip())
        _, preview = menu_for(f'{batch_id}/7')
        check('a composite whose folder is not there: disabled',
              preview is not None and not preview.isEnabled() and 'not there' in preview.toolTip(), preview.toolTip())

        started.clear()
        _, preview = menu_for(batch_id)
        preview.trigger()
        check('the batch row opens the full render over the partial slapcomp',
              preview.isEnabled() and started and started[-1][4] == str(render_v / 'beauty'), str(started))
        (denoise_v / 'beauty').mkdir()
        (denoise_v / 'beauty' / 'sh050_main_beauty_v0002.1001.exr').write_bytes(b'')
        started.clear()
        _, preview = menu_for(batch_id)
        preview.trigger()
        check('once denoised frames land, the batch row opens the denoise',
              started and started[-1][4] == str(denoise_v / 'beauty'), str(started))
        comp_v.mkdir(parents=True)
        (comp_v / 'sh050_comp_v0001.1001.exr').write_bytes(b'')
        _, preview = menu_for(f'{batch_id}/7')
        check('a merged composite with frames: enabled', preview is not None and preview.isEnabled(), preview.toolTip())
        started.clear()
        _, preview = menu_for(batch_id)
        preview.trigger()
        check('once composited frames land, the batch row opens the composite',
              started and started[-1][4] == str(comp_v), str(started))

        # Before the first frame (Remy, 2026-11-20): a render still queued
        # opens on the beauty folder its frames will land in.
        queued_v = shot / 'render' / 'main' / 'v0004'
        queued = make_batch(
            root, f'{project} render entity:/shots/sq010/sh050 tester',
            [[queue.QUEUED]], [[]],
            [{'name': 'full render main v0004', 'script': f'{workers}/render.py',
              'outputs': [str(queued_v / 'sh050_main_v0004.####.json')], 'frames': '1001-1010'}],
        )
        queued_id = f'local:{queued.name}'
        win._refresh_local()
        deadline = time.monotonic() + 10
        while f'{queued_id}/0' not in win._job_items and time.monotonic() < deadline:
            pump(app, 0.3)
        started.clear()
        _, preview = menu_for(f'{queued_id}/0')
        check('a render with no frame yet: enabled, the tooltip says they show as they land',
              preview is not None and preview.isEnabled() and 'as they land' in preview.toolTip(), preview.toolTip())
        preview.trigger()
        check('it starts Cinedex on the beauty folder to come, expecting the job\'s frames',
              started == [['cinedex', '--ocio', 'config.ocio', '--frames', str(queued_v / 'beauty'),
                           '--fps', '25', '--expect', '1001-1010']], str(started))

        warnings = []

        class Box(mw.QMessageBox):
            """Keeps the warning instead of showing it (modal: it would block)."""
            @staticmethod
            def warning(*args, **kwargs):
                warnings.append(args)

        saved_box = mw.QMessageBox
        mw.QMessageBox = Box

        def no_ocio():
            raise ValueError('$OCIO is not set')
        review_playlist.project_ocio = no_ocio
        try:
            _, preview = menu_for(f'{batch_id}/1')
            preview.trigger()
        finally:
            mw.QMessageBox = saved_box
        check('no $OCIO: a message box says so', len(warnings) == 1 and '$OCIO' in warnings[0][2], str(warnings))
    finally:
        (review_playlist.find_player, review_playlist.project_ocio, review_playlist._start) = saved
        frames_preview.row_fps = saved_fps
        mw.QMenu = saved_menu


def verify_priority(app: QApplication, win, project: str) -> None:
    """The Priority column and Set priority (Remy, 2026-11-20), against a
    fake farm: Deadline's job list and SetJobSetting are replaced, and any
    real deadlinecommand call fails the check."""
    from PySide6.QtWidgets import QMenu, QMessageBox, QSpinBox
    from tumblepipe.farm.manager import deadline_jobs, priority, rows
    from tumblepipe.farm.manager import window as mw

    sh010 = 'entity:/shots/sq010/sh010'
    mixed = f'{project} render {sh010} tester 2026/11/20 10:00:00'
    single = f'{project} playblast {sh010} tester 2026/11/20 11:00:00'
    docs = [
        farm_doc('p1', mixed, 1, '2026-11-20T10:00:00.000+01:00', sh010, project, QueuedChunks=1),
        farm_doc('p2', mixed, 1, '2026-11-20T10:00:00.000+01:00', sh010, project, QueuedChunks=1),
        farm_doc('q1', single, 1, '2026-11-20T11:00:00.000+01:00', sh010, project, QueuedChunks=1),
    ]
    pris = {'p1': 50, 'p2': 70, 'q1': 30}
    sent: list[tuple[list[str], int]] = []
    live_calls: list = []
    refuse = {'now': False}

    def fetch_jobs():
        out = []
        for doc in docs:
            doc = dict(doc, Props=dict(doc['Props'], Pri=pris[doc['_id']]))
            out.append(rows.farm_job_row(doc))
        return out

    def send_priority(ids, value):
        if refuse['now']:
            raise deadline_jobs.DeadlineError('SetJobSetting exited with code 1: no such job')
        sent.append((list(ids), value))
        for job_id in ids:
            pris[job_id] = value
        return 'Success'

    def no_real_deadline(*args, **kwargs):
        live_calls.append(args)
        raise AssertionError('the priority check reached for the real deadlinecommand')

    warnings: list[str] = []
    saved = (deadline_jobs.fetch_jobs, deadline_jobs.fetch_tasks, deadline_jobs.send_priority,
             deadline_jobs._command, QMessageBox.warning)
    deadline_jobs.fetch_jobs, deadline_jobs.send_priority = fetch_jobs, send_priority
    deadline_jobs.fetch_tasks = lambda job_id: []
    deadline_jobs._command = no_real_deadline
    QMessageBox.warning = staticmethod(lambda parent, title, text, *a, **k: warnings.append(text))

    def wait_for(condition, seconds=10.0):
        deadline = time.monotonic() + seconds
        while not condition() and time.monotonic() < deadline:
            pump(app, 0.1)
        pump(app, 0.2)

    def reread():
        win._farm_rows = []
        win._farm_loading = False
        win._refresh_farm()
        wait_for(lambda: bool(win._farm_rows))

    try:
        win._jobs.clearSelection()
        wait_for(lambda: not win._futures, 60)
        win._search.setText('')
        win._hide_finished.setChecked(False)
        win._farm_available, win._farm_error = True, None
        reread()
        tree = win._jobs
        check('the job list has a Priority column',
              tree.headerItem().text(mw.PRIORITY) == 'Priority', tree.headerItem().text(mw.PRIORITY))
        batch = win._batch_items.get(f'farm:{mixed}')
        job = win._job_items.get('p2')
        check('a batch whose jobs differ reads low–high', batch is not None and batch.text(mw.PRIORITY) == '50–70',
              batch.text(mw.PRIORITY) if batch is not None else 'not listed')
        check("a job reads its own", job is not None and job.text(mw.PRIORITY) == '70')
        local = next((item for key, item in win._batch_items.items() if key.startswith('local:')), None)
        check('a local row is not editable, a farm row is',
              local is not None and not (local.flags() & mw.Qt.ItemIsEditable)
              and bool(job.flags() & mw.Qt.ItemIsEditable))

        # Double-click edits only the Priority cell of a farm row.
        tree.editItem(local, mw.PRIORITY)
        pump(app, 0.1)
        check('a local row opens no editor', tree.indexWidget(tree.indexFromItem(local, mw.PRIORITY)) is None)
        tree.editItem(job, mw.NAME)
        pump(app, 0.1)
        check("a farm row's other cells open no editor", tree.indexWidget(tree.indexFromItem(job, mw.NAME)) is None)

        def edit(item, value=None):
            tree.editItem(item, mw.PRIORITY)
            pump(app, 0.1)
            editor = tree.indexWidget(tree.indexFromItem(item, mw.PRIORITY))
            if not isinstance(editor, QSpinBox):
                return None
            start = editor.value()
            if value is not None:
                editor.setValue(value)
            delegate = tree.itemDelegateForColumn(mw.PRIORITY)
            delegate.commitData.emit(editor)
            delegate.closeEditor.emit(editor)
            pump(app, 0.1)
            return start

        start = edit(batch)
        check("a farm row's Priority opens a 0..100 spin box at its most common value (the highest of a tie)",
              start == 70, str(start))
        pump(app, 0.3)
        check('leaving it untouched sends nothing (a mixed batch is not levelled)', not sent, str(sent))

        edit(batch, 80)
        wait_for(lambda: bool(sent))
        check('editing a batch row sets every job of it in one call', sent == [(['p1', 'p2'], 80)], str(sent))
        wait_for(lambda: win._batch_items[f'farm:{mixed}'].text(mw.PRIORITY) == '80')
        check('the next read shows it', win._batch_items[f'farm:{mixed}'].text(mw.PRIORITY) == '80',
              win._batch_items[f'farm:{mixed}'].text(mw.PRIORITY))
        check('the footer says so', 'Priority 80 set on 2 jobs' in win._message.text(), win._message.text())

        # The menu: presets, then Other…; only farm jobs.
        win._presets = priority.presets([('Low', 20), ('Rush', 90)])
        single_job = win._job_items['q1']
        tree.clearSelection()
        single_job.setSelected(True)
        win._batch_items[f'farm:{mixed}'].setSelected(True)
        local.setSelected(True)
        pump(app, 0.2)
        menu = QMenu()
        sub = win._add_priority_menu(menu, win._selected_rows())
        labels = [a.text() for a in sub.actions() if not a.isSeparator()]
        check('Set priority lists the presets, highest first, then Other…',
              labels == ['Rush (90)', 'Low (20)', 'Other…'], str(labels))
        check('and shows the selected farm jobs\' priorities', sub.title() == 'Set priority (30–80)', sub.title())
        before = len(sent)
        sub.actions()[0].trigger()
        wait_for(lambda: len(sent) > before)
        check('a preset sets the selected farm jobs, local ones left out',
              sent[before:] == [(['q1', 'p1', 'p2'], 90)] or sent[before:] == [(['p1', 'p2', 'q1'], 90)],
              str(sent[before:]))
        reread()
        tree.clearSelection()
        local.setSelected(True)
        pump(app, 0.2)
        local_menu = QMenu()
        local_only = win._add_priority_menu(local_menu, win._selected_rows())
        check('only local jobs selected: Set priority is greyed', not local_only.isEnabled())

        # A refusal is shown, not swallowed.
        refuse['now'] = True
        tree.clearSelection()
        pump(app, 0.1)
        win._set_priority([win._rows_by_id['q1']], 10)
        wait_for(lambda: bool(warnings))
        check('a refused change is a message box naming why',
              len(warnings) == 1 and 'no such job' in warnings[0], str(warnings))
        check('and an error in the footer', 'not set' in win._message.text(), win._message.text())
        check('nothing reached the real Deadline', not live_calls, str(live_calls))
    finally:
        (deadline_jobs.fetch_jobs, deadline_jobs.fetch_tasks, deadline_jobs.send_priority,
         deadline_jobs._command, QMessageBox.warning) = saved


def _kept_menu(menus: list):
    """A QMenu whose exec keeps its actions instead of showing it (exec
    would block offscreen), for the window to build menus with."""
    from tumblepipe.farm.manager import window as mw

    class Menu(mw.QMenu):
        def exec(self, *args):
            menus.append(list(self.actions()))

    return Menu


def _saved_layout() -> dict:
    path = TEMP / 'prefs' / 'asset_browser' / 'pipeline_prefs.json'
    if not path.exists():
        return {}
    return json.loads(path.read_bytes()).get('farm_manager', {})


def verify_layout(app: QApplication) -> None:
    """Panel toggles and the folding filters (#145), remembered between windows."""
    from tumblepipe.farm.manager import deadline_jobs, layout
    from tumblepipe.farm.manager import window as mw

    # The Workers panel reads the farm when shown: not the real one here.
    saved_fetch = deadline_jobs.fetch_workers
    deadline_jobs.fetch_workers = lambda: []
    try:
        _verify_layout(app, mw, layout)
    finally:
        deadline_jobs.fetch_workers = saved_fetch


def _verify_layout(app: QApplication, mw, layout) -> None:
    first = mw.ManagerWindow(None)
    first.show()
    pump(app, 0.5)
    try:
        shown = {panel: first.panel_shown(panel) for panel in layout.PANELS}
        check('a first window shows Details, Tasks and Log, and folds Workers',
              shown == {'details': True, 'tasks': True, 'log': True, 'workers': False}, str(shown))
        check('each panel has its toggle button, as the asset browser has',
              all(first._panel_buttons[p].isCheckable() for p in layout.PANELS)
              and first._workers_panel.isHidden() and first._details.isVisible())
        check('the filters are folded under the Filters button',
              not first._filter_row.isVisible() and first._filters_button.text() == 'Filters',
              first._filters_button.text())
        check('the name filter stays on the toolbar', first._search.isVisible())

        first._panel_buttons['details'].setChecked(False)
        pump(app, 0.1)
        check('Details off hides the details pane', not first._details.isVisible())
        first._panel_buttons['tasks'].setChecked(False)
        pump(app, 0.1)
        check('Tasks off hides the tasks, the log keeps the row',
              first._bottom_splitter.isVisible() and not first._panels['tasks'].isVisible())
        first._panel_buttons['log'].setChecked(False)
        pump(app, 0.1)
        check('Tasks and Log off: their row goes, the jobs keep the window',
              not first._bottom_splitter.isVisible() and first._jobs.isVisible())
        first._panel_buttons['workers'].setChecked(True)
        pump(app, 0.1)
        check('Workers on shows the workers panel', first._workers_panel.isVisible())

        first._filters_button.setChecked(True)
        pump(app, 0.1)
        check('the Filters button unfolds the filters', first._filter_row.isVisible()
              and first._source.isVisible() and first._hide_finished.isVisible())
        check('Reset filters is greyed while every filter is at its default',
              not first._reset_filters.isEnabled())
        first._hide_finished.setChecked(True)
        first._mine.setChecked(False)
        pump(app, 0.1)
        check('two filters away from their defaults: the button counts them',
              first._filters_button.text() == 'Filters (2)', first._filters_button.text())
        tip = first._filters_button.toolTip()
        check('and its tooltip names them', 'Hide finished: on' in tip and 'Only mine: off' in tip, tip)
        first._filters_button.setChecked(False)
        pump(app, 0.1)
        check('folded, the count stays in view', not first._filter_row.isVisible()
              and first._filters_button.text() == 'Filters (2)')
        first._on_reset_filters()
        pump(app, 0.1)
        check('Reset filters puts them back', first._filters_button.text() == 'Filters'
              and not first._hide_finished.isChecked() and first._mine.isChecked())
        first._filters_button.setChecked(True)
        pump(app, 0.1)
        saved = _saved_layout()
        check('the layout is in the prefs file',
              saved.get('panels') == {'details': False, 'tasks': False, 'log': False, 'workers': True}
              and saved.get('filters_open') is True, str(saved))
    finally:
        first.close()
        pump(app, 0.2)

    second = mw.ManagerWindow(None, rows.LOCAL)
    second.show()
    pump(app, 0.5)
    try:
        shown = {panel: second.panel_shown(panel) for panel in layout.PANELS}
        check('the next window opens as the last was left',
              shown == {'details': False, 'tasks': False, 'log': False, 'workers': True}
              and second._filter_row.isVisible() and not second._details.isVisible(), str(shown))
        check('opened on "This machine": the Filters button counts it',
              second._filters_button.text() == 'Filters (1)'
              and 'Show: This machine' in second._filters_button.toolTip(), second._filters_button.toolTip())
        for panel in layout.PANELS:
            second._panel_buttons[panel].setChecked(layout.DEFAULT_SHOWN[panel])
        second._filters_button.setChecked(False)
        pump(app, 0.1)
    finally:
        second.close()
        pump(app, 0.2)


def verify_open_output_key(app: QApplication, win, done: Path) -> None:
    """Ctrl+O opens the selected job's output folder (#146), as on Deadline."""
    from PySide6.QtGui import QKeySequence
    from PySide6.QtTest import QTest
    from tumblepipe.farm.manager import window as mw

    action = win._open_output_action
    check('Open output folder is bound to Ctrl+O',
          action.shortcut() == QKeySequence('Ctrl+O'), action.shortcut().toString())
    check('the button says the key', 'Ctrl+O' in win._open_output.toolTip(), win._open_output.toolTip())
    win._jobs.clearSelection()
    pump(app, 0.1)
    check('with nothing selected it is greyed', not action.isEnabled())
    done_id = f'local:{done.name}'
    win._job_items[f'{done_id}/0'].setSelected(True)
    pump(app, 0.5)
    check('a job with an output enables it', action.isEnabled())

    opened: list = []
    saved = mw.desktop.open_in_file_browser
    mw.desktop.open_in_file_browser = lambda path: opened.append(Path(path))
    saved_menu = mw.QMenu
    menus: list[list] = []
    mw.QMenu = _kept_menu(menus)
    try:
        win._on_job_menu(win._jobs.visualItemRect(win._job_items[f'{done_id}/0']).center())
        first_task = win._task_tree.topLevelItem(0)
        if first_task is not None:
            win._task_tree.setCurrentItem(first_task)
            first_task.setSelected(True)
            pump(app, 0.2)
            win._on_task_menu(win._task_tree.visualItemRect(first_task).center())
        check('the job menu has it, with its key',
              bool(menus) and action in menus[0] and action.shortcut().toString() == 'Ctrl+O')
        check('the task menu has it first', len(menus) > 1 and menus[1] and menus[1][0] is action,
              str([a.text() for a in menus[1]]) if len(menus) > 1 else 'no task menu')
        win.activateWindow()
        win._jobs.setFocus()
        pump(app, 0.2)
        QTest.keyClick(win._jobs, mw.Qt.Key_O, mw.Qt.ControlModifier)
        pump(app, 0.2)
        if win.isActiveWindow():
            check("Ctrl+O opens the job's output folder", opened == [TEMP / 'out'], str(opened))
        else:
            # A window shortcut needs the window active, which the offscreen
            # platform may not make it: the action the key is bound to, then.
            print('  (the window is not active offscreen: the key itself not pressed)')
            action.trigger()
            check("the key's action opens the job's output folder", opened == [TEMP / 'out'], str(opened))
    finally:
        mw.desktop.open_in_file_browser = saved
        mw.QMenu = saved_menu


def worker_doc(name: str, status: str = 'Idle', enabled: str = 'True', job: str = '', **extra) -> dict:
    """``GetSlave``'s ``result`` for a worker (deadline-mcp's fixture keys)."""
    return {'SlaveName': name, 'SlaveStatus': status, 'Enabled': enabled, 'CurrentJobName': job,
            'CurrentJobId': extra.pop('job_id', ''), 'CurrentJobUser': extra.pop('user', ''),
            'CurrentTaskNames': extra.pop('task', ''), 'CurrentTaskProgresses': extra.pop('progress', ''),
            'Pools': extra.pop('pools', ''), 'Groups': extra.pop('groups', ''), 'SlaveMessage': '', **extra}


def verify_workers(app: QApplication, win, project: str) -> None:
    """The Workers panel and Workers… (#144), against a fake farm: the job
    list, the worker reads and the list write are replaced, and any real
    deadlinecommand call fails the check."""
    from PySide6.QtWidgets import QMessageBox
    from tumblepipe.farm.manager import deadline_jobs, layout, workers
    from tumblepipe.farm.manager import window as mw
    from tumblepipe.farm.manager.workers_panel import W_GROUPS, W_JOB, W_POOLS, W_STATE, WorkerListDialog

    sh010 = 'entity:/shots/sq010/sh010'
    batch = f'{project} render {sh010} tester 2026/12/02 10:00:00'
    docs = [
        farm_doc('w1', batch, 1, '2026-12-02T10:00:00.000+01:00', sh010, project, QueuedChunks=1),
        farm_doc('w2', batch, 1, '2026-12-02T10:00:00.000+01:00', sh010, project, QueuedChunks=1),
        farm_doc('w3', batch, 1, '2026-12-02T10:00:00.000+01:00', sh010, project, QueuedChunks=1),
    ]
    lists = {'w1': (['worker-02'], False), 'w2': ([], False), 'w3': (['worker-01', 'worker-02'], True)}
    farm_workers = [
        worker_doc('worker-01', 'Rendering', job='sh010 render', task='3', progress='42 %',
                   pools='rnd,proj', groups='houdini,karma'),
        worker_doc('worker-02', 'Idle', pools='proj'),
        worker_doc('worker-03', 'Offline', enabled='False'),
    ]
    sent: list = []
    live_calls: list = []

    def fetch_jobs():
        return [rows.farm_job_row(dict(doc, Props=dict(
            doc['Props'], ListedSlaves=lists[doc['_id']][0], White=lists[doc['_id']][1])))
            for doc in docs]

    def send_worker_list(ids, names):
        sent.append((list(ids), list(names)))
        for job_id in ids:
            lists[job_id] = (list(names), lists[job_id][1])
        return 'Success'

    def no_real_deadline(*args, **kwargs):
        live_calls.append(args)
        raise AssertionError('the workers check reached for the real deadlinecommand')

    warnings: list[str] = []
    saved = (deadline_jobs.fetch_jobs, deadline_jobs.fetch_tasks, deadline_jobs.fetch_workers,
             deadline_jobs.send_worker_list, deadline_jobs._command, QMessageBox.warning, mw.QMenu)
    deadline_jobs.fetch_jobs, deadline_jobs.send_worker_list = fetch_jobs, send_worker_list
    deadline_jobs.fetch_tasks = lambda job_id: []
    deadline_jobs.fetch_workers = lambda: [workers.worker_row(doc) for doc in farm_workers]
    deadline_jobs._command = no_real_deadline
    QMessageBox.warning = staticmethod(lambda parent, title, text, *a, **k: warnings.append(text))
    menus: list[list] = []
    mw.QMenu = _kept_menu(menus)

    def wait_for(condition, seconds=10.0):
        deadline = time.monotonic() + seconds
        while not condition() and time.monotonic() < deadline:
            pump(app, 0.1)
        pump(app, 0.2)

    def reread():
        win._farm_rows = []
        win._farm_loading = False
        win._refresh_farm()
        wait_for(lambda: bool(win._farm_rows))

    try:
        wait_for(lambda: not win._futures, 60)
        win._search.setText('')
        win._farm_available, win._farm_error = True, None
        reread()
        win._worker_rows = None
        win._panel_buttons[layout.WORKERS].setChecked(True)
        wait_for(lambda: win._worker_rows is not None)
        panel = win._workers_panel
        items = {panel._tree.topLevelItem(i).text(0): panel._tree.topLevelItem(i)
                 for i in range(panel._tree.topLevelItemCount())}
        check('the Workers panel lists the farm\'s workers', sorted(items) == ['worker-01', 'worker-02', 'worker-03'],
              str(sorted(items)))
        one = items.get('worker-01')
        check('with state, job, pools and groups',
              one is not None and one.text(W_STATE) == 'Rendering' and one.text(W_JOB) == 'sh010 render'
              and one.text(W_POOLS) == 'rnd, proj' and one.text(W_GROUPS) == 'houdini, karma')
        check('a disabled worker reads Disabled', items['worker-03'].text(W_STATE) == workers.DISABLED)
        check('the header counts them', panel._label.text() == 'Workers: 3 · 1 rendering · 1 idle',
              panel._label.text())

        tree = win._jobs
        tree.clearSelection()
        win._job_items['w1'].setSelected(True)
        pump(app, 0.3)
        values = {key: value for _title, details in win._detail_sections() for key, value in
                  ((d.key, d.value) for d in details)}
        check("a job's details say which workers may take it", values.get('Workers') == 'all but worker-02',
              str(values.get('Workers')))

        local = next((item for key, item in win._batch_items.items() if key.startswith('local:')), None)
        tree.clearSelection()
        local.setSelected(True)
        pump(app, 0.2)
        menus.clear()
        win._on_job_menu(tree.visualItemRect(local).center())
        entry = next((a for a in menus[0] if a.text() == 'Workers…'), None) if menus else None
        check("Workers… is greyed for this machine's jobs, saying why",
              entry is not None and not entry.isEnabled() and entry.toolTip() == workers.LOCAL_TIP)

        tree.clearSelection()
        win._batch_items[f'farm:{batch}'].setSelected(True)
        pump(app, 0.2)
        farm = [row for row in win._selected_rows() if row.source == rows.FARM]
        dialog = WorkerListDialog([(row.name, row.worker_list) for row in farm], win.worker_names(farm), win)
        ticks = dialog.ticks()
        check('the dialog ticks partly where the jobs differ, fully where they agree',
              ticks == {'worker-01': True, 'worker-02': None, 'worker-03': None}, str(ticks))
        ok = dialog._buttons.button(dialog._buttons.StandardButton.Ok)
        check('OK is greyed until a tick changes', not ok.isEnabled())
        dialog._items['worker-03'].setCheckState(0, mw.Qt.Unchecked)
        pump(app, 0.1)
        check('unticking a worker keeps it off', dialog.changes() == (['worker-03'], []) and ok.isEnabled(),
              str(dialog.changes()))
        dialog._set_all(mw.Qt.Unchecked)
        pump(app, 0.1)
        check('unticking all would leave the allow-list job no worker: refused',
              not ok.isEnabled() and 'no worker' in dialog._warning.text(), dialog._warning.text())
        dialog.close()

        before = len(sent)
        win._apply_worker_lists([row.id for row in farm], ['worker-03'], [])
        wait_for(lambda: 'Workers changed' in win._message.text())
        check('OK sends one list per result, the allow list left alone',
              sorted(sent[before:]) == [(['w1'], ['worker-02', 'worker-03']), (['w2'], ['worker-03'])],
              str(sent[before:]))
        check('and the footer says so', 'Workers changed for 2 jobs' in win._message.text(), win._message.text())
        reread()
        check('the next read shows it', win._rows_by_id['w2'].worker_list.workers == ('worker-03',),
              str(win._rows_by_id['w2'].worker_list))
        before = len(sent)
        win._apply_worker_lists(['w3'], ['worker-01', 'worker-02'], [])
        wait_for(lambda: 'left unchanged' in win._message.text())
        check('a change that would leave a job no worker sends nothing for it',
              sent[before:] == [], str(sent[before:]))
        check('nothing reached the real Deadline', not live_calls, str(live_calls))
        check('no warning was raised', not warnings, str(warnings))
    finally:
        (deadline_jobs.fetch_jobs, deadline_jobs.fetch_tasks, deadline_jobs.fetch_workers,
         deadline_jobs.send_worker_list, deadline_jobs._command, QMessageBox.warning, mw.QMenu) = saved
        win._panel_buttons[layout.WORKERS].setChecked(False)


DISPATCH_RECORD = REPO_ROOT / 'tests' / 'data' / 'farm_manager_dispatch.json'


def _dispatch_cases():
    """Each background result the window gets back, done and failed:
    ``(label, kind, payload, outcome, value)``. The payload is what the
    window submitted beside the call; the current job is ``job-1``."""
    from tumblepipe.apps.deadline import DeadlineNotInstalled
    from tumblepipe.farm.manager import cleanup
    boom = RuntimeError('boom')
    return [
        ('farm jobs read', 'farm_jobs', (), 'done', []),
        ('farm jobs failed', 'farm_jobs', (), 'failed', boom),
        ('farm jobs, no Deadline Client', 'farm_jobs', (), 'failed', DeadlineNotInstalled('none here')),
        ('tasks of the shown job', 'farm_tasks', ('job-1',), 'done', ['t']),
        ('tasks of another job', 'farm_tasks', ('job-2',), 'done', ['t']),
        ('tasks failed', 'farm_tasks', ('job-1',), 'failed', boom),
        ('reports of the shown task', 'farm_reports', ('job-1', '1-2'), 'done', ['r']),
        ('reports of another task', 'farm_reports', ('job-1', '3-4'), 'done', ['r']),
        ('reports failed', 'farm_reports', ('job-1', '1-2'), 'failed', boom),
        ('report text of another report', 'farm_report_text', ('p.txt',), 'done', 'text'),
        ('report text failed', 'farm_report_text', ('p.txt',), 'failed', boom),
        ('farm control sent', 'farm_control', ('suspend', 2), 'done', 'ok'),
        ('farm control failed', 'farm_control', ('delete', 1), 'failed', boom),
        ('priority set', 'farm_priority', (60, 3), 'done', 60),
        ('priority failed', 'farm_priority', (60, 3), 'failed', boom),
        ('presets read', 'presets', (), 'done', ['p']),
        ('presets failed', 'presets', (), 'failed', boom),
        ('cleanup done', 'farm_cleanup', ('finished',), 'done', (cleanup.Cleaned(2, 5), 0)),
        ('cleanup short', 'farm_cleanup', ('failed',), 'done', (cleanup.Cleaned(1, 1, 'denied'), 2)),
        ('cleanup failed', 'farm_cleanup', ('failed',), 'failed', boom),
        ('run here planned', 'run_here', ('job-1',), 'done', 'plan'),
        ('run here failed', 'run_here', ('job-1',), 'failed', boom),
        ('render again planned', 'render_again_plan', ('job-1',), 'done', 'plan'),
        ('render again plan failed', 'render_again_plan', ('job-1',), 'failed', boom),
        ('render again, local work', 'render_again', (3,), 'done', True),
        ('render again, farm only', 'render_again', (1,), 'done', False),
        ('render again failed', 'render_again', (3,), 'failed', boom),
        ('failure of the shown job', 'job_failure', ('job-1',), 'done', [('abel', 'No licence')]),
        ('failure of another job', 'job_failure', ('job-2',), 'done', [('abel', 'No licence')]),
        ('failure unreadable', 'job_failure', ('job-1',), 'failed', boom),
        ('context of the shown job', 'job_context', ('job-1',), 'done', {'a': 1}),
        ('context of another job', 'job_context', ('job-2',), 'done', {'a': 1}),
        ('context failed', 'job_context', ('job-1',), 'failed', boom),
        ('machine sampled', 'machine', (), 'done', 'stats'),
        ('machine failed', 'machine', (), 'failed', boom),
        ('workers read', 'workers', (), 'done', []),
        ('workers failed', 'workers', (), 'failed', boom),
        ('workers, no Deadline Client', 'workers', (), 'failed', DeadlineNotInstalled('none here')),
        ('worker lists set', 'worker_lists', (), 'done', (2, 0)),
        ('worker lists set, some left out', 'worker_lists', (), 'done', (1, 1)),
        ('worker lists failed', 'worker_lists', (), 'failed', boom),
    ]


def _handlers(win, kind: str, payload: tuple):
    """The ``(on_done, on_failed)`` the window's call sites pair with the
    background call ``kind`` (submitted with ``payload``)."""
    if kind == 'farm_jobs':
        return win._farm_jobs_read, win._farm_jobs_failed
    if kind == 'farm_tasks':
        return (lambda tasks: win._farm_tasks_read(payload[0], tasks)), win._deadline_read_failed
    if kind == 'farm_reports':
        return (lambda reports: win._farm_reports_read(('farm', *payload), reports)), win._deadline_read_failed
    if kind == 'farm_report_text':
        return (lambda text: win._report_text_read(payload[0], text)), win._deadline_read_failed
    if kind == 'farm_control':
        command, count = payload
        return (lambda _output: win._farm_control_sent(command, count)), (lambda error: win._farm_control_failed(command, error))
    if kind == 'farm_priority':
        value, count = payload
        return (lambda took: win._farm_priority_set(took, count)), (lambda error: win._farm_priority_failed(value, error))
    if kind == 'presets':
        return win._presets_read, win._presets_failed
    if kind == 'farm_cleanup':
        return win._farm_cleanup_done, win._farm_cleanup_failed
    if kind == 'run_here':
        return win._confirm_run_here, win._run_here_failed
    if kind == 'render_again_plan':
        return win._confirm_render_again, (lambda error: win._render_again_failed(error, started=False))
    if kind == 'render_again':
        return (lambda local: win._render_again_done(payload[0], local)), (lambda error: win._render_again_failed(error, started=True))
    if kind == 'job_failure':
        return (lambda errors: win._job_failure_read(payload[0], errors)), (lambda error: win._job_failure_unreadable(payload[0], error))
    if kind == 'job_context':
        return (lambda context: win._job_context_read(payload[0], context)), (lambda error: win._job_context_failed(payload[0], error))
    if kind == 'machine':
        return win._machine_sampled, win._machine_sample_failed
    if kind == 'workers':
        return win._workers_read, win._workers_failed
    if kind == 'worker_lists':
        return win._worker_lists_set, win._worker_lists_failed
    raise KeyError(kind)


def deliver(win, kind: str, payload: tuple, outcome: str, value) -> None:
    """Hand ``win`` the result of the background call ``kind`` submitted
    with ``payload``: its value, or the error it raised."""
    on_done, on_failed = _handlers(win, kind, payload)
    (on_done if outcome == 'done' else on_failed)(value)


def _dispatch_effects(app: QApplication, win, kind, payload, outcome, value) -> dict:
    """What delivering one result does: the window methods it calls (with
    their arguments) and the state it leaves, from a fixed starting state."""
    from types import SimpleNamespace
    from tumblepipe.farm.manager import window as mw
    calls: list = []

    def recorder(name):
        return lambda *args, **kwargs: calls.append([name, repr(args), repr(sorted(kwargs.items()))])

    names = ('_say', '_refresh_farm', '_refresh_local', '_show_tasks', '_show_reports', '_set_log_text',
             '_update_status', '_update_details', '_sync_jobs', '_confirm_run_here', '_confirm_render_again')
    saved = {name: getattr(win, name) for name in names}
    saved_warning, saved_start = mw.QMessageBox.warning, mw.runner.ensure_running
    for name in names:
        setattr(win, name, recorder(name))
    mw.QMessageBox.warning = staticmethod(lambda _parent, title, text: calls.append(['warning', title, text]))
    mw.runner.ensure_running = lambda root=None: calls.append(['ensure_running'])
    win._current_job = SimpleNamespace(id='job-1', source=rows.FARM)
    win._log_key = ('farm', 'job-1', '1-2')
    win._tasks = ['shown']
    win._farm_loading, win._farm_rows, win._farm_error, win._farm_available = True, ['old'], 'old', True
    win._presets, win._job_failures, win._contexts = [], {}, {}
    win._contexts_loading = {'job-1', 'job-2'}
    win._machine_loading, win._machine_stats = True, 'old'
    win._farm_updated = ''
    try:
        deliver(win, kind, payload, outcome, value)
    finally:
        for name, method in saved.items():
            setattr(win, name, method)
        mw.QMessageBox.warning, mw.runner.ensure_running = saved_warning, saved_start
    state = {
        name: repr(getattr(win, name)) for name in (
            '_farm_loading', '_farm_rows', '_farm_error', '_farm_available', '_presets',
            '_job_failures', '_contexts', '_machine_loading', '_machine_stats',
        )
    }
    state['_contexts_loading'] = repr(sorted(win._contexts_loading))
    state['_farm_updated set'] = bool(win._farm_updated)
    return {'calls': calls, 'state': state}


def verify_dispatch(app: QApplication) -> None:
    """Every background result reaches its own handler: for each kind the
    window submits, done and failed, the methods it calls and the state it
    leaves reproduce ``tests/data/farm_manager_dispatch.json``."""
    from tumblepipe.farm.manager import window as mw
    other = mw.ManagerWindow(None, rows.LOCAL)
    pump(app, 0.5)
    other._machine_timer.stop()
    other._futures_timer.stop()
    try:
        got = {label: _dispatch_effects(app, other, *case) for label, *case in _dispatch_cases()}
    finally:
        other.close()
        pump(app, 0.2)
    if '--record-dispatch' in sys.argv:
        DISPATCH_RECORD.write_bytes((json.dumps(got, indent=1, sort_keys=True) + '\n').encode('utf-8'))
        print(f'  recorded {len(got)} cases')
    want = json.loads(DISPATCH_RECORD.read_bytes())
    for label in want:
        check(f'dispatch: {label}', got.get(label) == want[label], json.dumps(got.get(label))[:400])
    check('dispatch: every case recorded', sorted(got) == sorted(want), str(sorted(set(got) ^ set(want))))


def verify_close(app: QApplication) -> None:
    """Closing releases the Show combo's model (``release_kept_references``),
    which emits its currentIndexChanged; up to 1.120.2 that reached
    ``_refresh_farm`` on the shut-down executor and a traceback
    (``cannot schedule new futures after shutdown``) printed on every close
    of a window showing This machine (live check, 2026-11-22)."""
    from tumblepipe.farm.manager import window as mw
    errors = []
    saved = sys.excepthook
    sys.excepthook = lambda kind, value, tb: errors.append(f'{kind.__name__}: {value}')
    try:
        other = mw.ManagerWindow(None, rows.LOCAL)
        other.show()
        pump(app, 0.8)
        other._farm_available = True  # As where a Deadline Client answers.
        other._farm_loading = False
        other.close()
        pump(app, 0.3)
    finally:
        sys.excepthook = saved
    check('closing a window on This machine raises nothing in its slots', not errors, '; '.join(errors))


def verify_ui_scale(app: QApplication) -> None:
    """Houdini's UI scale reaches every size the window sets (live check,
    2026-12-04, HOUDINI_UISCALE=200: "Statu", "Retry faile", "Job detai"
    and a cut-off Open log file, all bare pixels at 1x beside 2x text).

    At each scale (the theme's UI_SCALE, read by `scaled` at call time) a
    window is built on a screen large enough for it, then the default is
    held to a small screen."""
    from tumbletrove.common import theme
    from tumblepipe.farm.manager import layout as panel_layout
    from tumblepipe.farm.manager import window as mw

    saved_scale, saved_screen = theme.UI_SCALE, mw._available_size
    large = (6000, 4000)
    try:
        for scale in (1.0, 1.5, 2.0):
            theme.UI_SCALE = scale
            s = theme.scaled
            mw._available_size = lambda _parent: large
            win = mw.ManagerWindow(None, rows.LOCAL)
            win.show()
            pump(app, 0.6)
            tag = f'at {scale}x:'
            tasks = win._task_tree
            want = {c: s(w) for c, w in mw.TASK_WIDTHS.items()}
            got = {c: tasks.columnWidth(c) for c in want}
            check(f'{tag} the task list\'s fixed columns are scaled', got == want, f'{got} != {want}')
            check(f'{tag} the job list\'s Progress column is scaled',
                  win._jobs.columnWidth(mw.PROGRESS) == s(mw.PROGRESS_WIDTH),
                  str(win._jobs.columnWidth(mw.PROGRESS)))
            check(f'{tag} the details\' key column and least width are scaled',
                  win._details.columnWidth(mw.D_KEY) == s(mw.DETAILS_KEY_WIDTH)
                  and win._details.minimumWidth() == s(mw.DETAILS_MIN_WIDTH),
                  f'{win._details.columnWidth(mw.D_KEY)}, {win._details.minimumWidth()}')
            heights = {head.height() for head in win._pane_heads}
            tallest = max(w.sizeHint().height() for w in (
                win._open_log, win._follow, win._report_combo, win._log_label, win._tasks_label))
            check(f'{tag} the pane headers share a height that fits Open log file',
                  len(heights) == 1 and min(heights) >= tallest and min(heights) >= s(mw.PANE_HEADER_HEIGHT),
                  f'headers {sorted(heights)}, tallest widget {tallest}')
            default = tuple(s(side) for side in panel_layout.DEFAULT_SIZE)
            check(f'{tag} on a large screen the window opens at the default size, scaled',
                  (win.width(), win.height()) == default, f'{win.width()}x{win.height()} != {default}')
            bar = win._action_bar
            check(f'{tag} the job actions\' row asks no more than the default width',
                  max(bar.sizeHint().width(), bar.minimumSize().width()) <= default[0],
                  f'{bar.sizeHint().width()} > {default[0]}')
            buttons = list(win._action_buttons.values()) + [win._open_job_dir, win._open_output]
            narrow = [f'{b.text()} {b.width()} < {b.sizeHint().width()}'
                      for b in buttons if b.width() < b.sizeHint().width()]
            check(f'{tag} at the default size no job action is narrower than its text', not narrow,
                  '; '.join(narrow))
            # The stylesheet's text size is what the buttons above are sized
            # by, so they are checked against text as large as Houdini's.
            check(f'{tag} the text is scaled', win._open_log.font().pixelSize() == s(mw.BODY_FONT_PX),
                  str(win._open_log.font().pixelSize()))
            win.close()
            pump(app, 0.2)

            small = (1280, 720)
            margin = s(panel_layout.SCREEN_MARGIN)
            minimum, fitted = mw.default_window_sizes(small)
            check(f'{tag} on a small screen the default and least sizes fit it',
                  fitted == panel_layout.fit_to_screen(default, small, margin)
                  and all(f <= a for f, a in zip(fitted, small))
                  and all(m <= f for m, f in zip(minimum, fitted)),
                  f'default {fitted}, least {minimum}, screen {small}')
        theme.UI_SCALE = 1.0
        mw._available_size = lambda _parent: (1280, 720)
        win = mw.ManagerWindow(None, rows.LOCAL)
        win.show()
        pump(app, 0.4)
        check('at 1x a window opened on a 1280x720 screen stays on it',
              win.width() <= 1280 and win.height() <= 720, f'{win.width()}x{win.height()}')
        win.close()
        pump(app, 0.2)
    finally:
        theme.UI_SCALE, mw._available_size = saved_scale, saved_screen


def main() -> int:
    app = QApplication.instance() or QApplication(sys.argv[:1])
    # The command lines below are a session's with no current project: one
    # (`$TH_PROJECT_PATH`) adds `--project`, which `verify_preview_notice` checks
    # on its own (#160).
    os.environ.pop('TH_PROJECT_PATH', None)
    root = queue.root()
    project = 'VerifyProj'
    done = make_batch(root, f'{project} render sh010 tester', [[queue.COMPLETED] * 2, [queue.FAILED, queue.COMPLETED]], [[], [0]])
    live = make_batch(root, f'{project} publish sh020 tester', [[queue.RENDERING, queue.QUEUED], [queue.QUEUED]], [[], [0]])
    started = []
    runner.ensure_running = lambda root_path=None: started.append(root_path) or False

    from tumblepipe.farm.manager import window as manager_window
    manager_window.runner.ensure_running = runner.ensure_running
    manager_window._identity = lambda: ('tester', project)
    win = manager_window.ManagerWindow()
    win.show()
    pump(app, 1.5)

    print('1. local batches and jobs')
    batches = win._batch_items
    local_keys = [k for k in batches if k.startswith('local:')]
    check('both local batches listed', len(local_keys) == 2, str(local_keys))
    states = {row.id: row.status for row in win._local_rows}
    done_id = f'local:{done.name}'
    check('finished batch: job 0 completed, job 1 failed',
          [states[f'{done_id}/0'], states[f'{done_id}/1']] == [queue.COMPLETED, queue.FAILED], str(states))
    live_id = f'local:{live.name}'
    check('live batch: job 0 rendering, job 1 pending on it',
          [states[f'{live_id}/0'], states[f'{live_id}/1']] == [queue.RENDERING, queue.PENDING], str(states))
    check('newest batch first', win._jobs.topLevelItem(0).data(0, manager_window.KEY_ROLE) == live_id)

    print('1b. status dots, red failed names, the legend')
    mw = manager_window
    red = QColor(mw.DANGER).name()

    def name_colour(item, column=mw.NAME):
        return item.foreground(column).color().name()

    failed_job = win._job_items[f'{done_id}/1']
    done_job = win._job_items[f'{done_id}/0']
    check('every job and batch row has a status dot before its name',
          all(not item.icon(mw.NAME).isNull()
              for item in list(win._job_items.values()) + list(win._batch_items.values())))
    check("the dot is the state's own (one icon per state)",
          failed_job.icon(mw.NAME).cacheKey() == mw.status_dot(queue.FAILED).cacheKey()
          and done_job.icon(mw.NAME).cacheKey() == mw.status_dot(queue.COMPLETED).cacheKey())
    check("a failed job's name is red", name_colour(failed_job) == red, name_colour(failed_job))
    check('its batch, failed too, has a red name', name_colour(batches[done_id]) == red,
          name_colour(batches[done_id]))
    check("a completed job's name is not red", name_colour(done_job) != red, name_colour(done_job))
    check("a live batch's name is not red", name_colour(batches[live_id]) != red)
    check('the legend lists every state but unknown, in order',
          list(win._legend) == list(rows.LEGEND), str(list(win._legend)))
    check('each legend state has a colour and a tip',
          all(state in mw.STATUS_COLOURS and mw.STATUS_TIPS.get(state) for state in rows.LEGEND))
    colours = [mw.STATUS_COLOURS[state] for state in rows.LEGEND]
    check('no two legend states share a colour', len(set(colours)) == len(colours), str(colours))
    check('the legend is shown', all(label.isVisible() for label in win._legend.values()))

    print('2. tasks and logs')
    win._jobs.clearSelection()
    win._job_items[f'{done_id}/1'].setSelected(True)
    pump(app, 0.3)
    check('tasks of the selected job listed', len(win._tasks) == 2, str(win._tasks))
    task = win._selected_task()
    check('the failed task is picked', task is not None and task.status == queue.FAILED, str(task))
    pump(app, 1.2)
    check('its log is shown', 'log of job 1 task 0' in win._log.toPlainText(), win._log.toPlainText()[:200])
    check('its error is in the task row', 'return code' in win._task_items[0].text(manager_window.T_ERROR))
    failed_task = win._task_items[0]
    check('the failed task has its dot and a red number',
          not failed_task.icon(manager_window.T_TASK).isNull()
          and failed_task.foreground(manager_window.T_TASK).color().name() == QColor(manager_window.DANGER).name())

    win._jobs.clearSelection()
    win._job_items[f'{live_id}/0'].setSelected(True)
    pump(app, 1.2)
    with open(queue.log_path(live, 0, 0), 'a', encoding='utf-8') as handle:
        handle.write('Progress: 60 %\nappended line\n')
    pump(app, 1.5)
    check('a rendering task\'s log is followed', 'appended line' in win._log.toPlainText(), win._log.toPlainText()[-200:])

    print('3. local actions')
    win._run_action('suspend')
    requests = queue.pending_requests(live)
    check('Suspend writes a request for the job', [d for _p, d in requests] == [{'command': 'suspend', 'job': 0}], str(requests))
    check('and starts the runner if it stopped', len(started) == 1)
    win._jobs.clearSelection()
    win._batch_items[done_id].setSelected(True)
    pump(app, 0.2)
    win._run_action('retry')
    requests = [d for _p, d in queue.pending_requests(done)]
    check('Retry on a batch row asks for every job of it',
          requests == [{'command': 'retry', 'job': 0}, {'command': 'retry', 'job': 1}], str(requests))
    check('farm-only actions are disabled for local jobs',
          not win._action_buttons['delete'].isEnabled() and not win._action_buttons['requeue'].isEnabled())

    print('4. filters')
    win._source.setCurrentIndex(win._source.findData('farm'))
    pump(app, 0.3)
    check('"Render farm" hides the local rows', not any(k.startswith('local:') for k in win._batch_items))
    win._source.setCurrentIndex(win._source.findData(None))
    pump(app, 0.3)

    print('5. the Deadline farm')
    from tumblepipe.apps.deadline import deadline_setup_problem
    if deadline_setup_problem() is not None:
        print('  (no Deadline Client here; skipped)')
    else:
        win._mine.setChecked(False)
        win._this_project.setChecked(False)
        deadline = time.monotonic() + 30
        while not win._farm_rows and time.monotonic() < deadline and not win._farm_error:
            pump(app, 0.2)
        check('farm jobs arrive', bool(win._farm_rows), win._farm_error or '')
        check('and list as Farm batch rows', any(k.startswith('farm:') for k in win._batch_items))
        if win._farm_rows:
            failed = next((r for r in win._farm_rows if r.errors), win._farm_rows[0])
            win._jobs.clearSelection()
            item = win._job_items.get(failed.id)
            if item is not None:
                item.parent().setExpanded(True)
                item.setSelected(True)
                deadline = time.monotonic() + 30
                while not win._tasks and time.monotonic() < deadline:
                    pump(app, 0.2)
                check('a farm job\'s tasks load', bool(win._tasks))
                deadline = time.monotonic() + 40
                while (not win._log.toPlainText() or win._log.toPlainText().startswith('Reading')) and time.monotonic() < deadline:
                    pump(app, 0.2)
                text = win._log.toPlainText()
                check('its task reports load', bool(text) and not text.startswith('Could not'), text[:200])

    print('6. clean up (a fake farm: nothing reaches Deadline)')
    verify_cleanup(app, win, root, project, done, live)

    print('7. a failed batch still working says both; short columns fit (#46)')
    mixed = make_batch(root, f'{project} render sh030 tester', [[queue.FAILED], [queue.RENDERING]], [[], []])
    win._refresh_local()
    mixed_id = f'local:{mixed.name}'
    deadline = time.monotonic() + 10
    while mixed_id not in win._batch_items and time.monotonic() < deadline:
        pump(app, 0.3)
    item = win._batch_items.get(mixed_id)
    check('a batch with a failed and a rendering job reads "rendering · 1 failed"',
          item is not None and item.text(mw.STATUS) == 'rendering · 1 failed',
          item.text(mw.STATUS) if item is not None else 'not listed')
    check('and keeps its failed dot', item is not None
          and item.icon(mw.NAME).cacheKey() == mw.status_dot(queue.FAILED).cacheKey())
    header = win._jobs.header()
    check('Status, Submitted, Where, Tasks, User and Errors fit their text',
          all(header.sectionResizeMode(c) == mw.QHeaderView.ResizeToContents
              for c in (mw.STATUS, mw.SUBMITTED, mw.WHERE_COL, mw.TASKS, mw.USER, mw.ERRORS)))
    check('the Submitted cell carries its full time as a tooltip',
          item is not None and item.toolTip(mw.SUBMITTED) != '')

    print('8. preview frames ready: the notice, the tinted job, Open folder (#75)')
    verify_preview_notice(app, win, root, project)

    print('9. Preview in Cinedex on the job menu (#85)')
    verify_preview_in_cinedex(app, win, root, project)

    print('10. Priority: the column, editing it, Set priority (a fake farm)')
    verify_priority(app, win, project)

    print('11. closing on "Show: This machine" raises nothing')
    verify_close(app)

    print('12. every background result reaches its own handler')
    verify_dispatch(app)

    print('13. the layout: panel toggles, the folding filters, remembered (#145)')
    verify_layout(app)

    print('14. Ctrl+O opens the output folder (#146)')
    verify_open_output_key(app, win, done)

    print('15. workers: the panel and Workers… (a fake farm, #144)')
    verify_workers(app, win, project)

    print('16. Houdini\'s UI scale: column widths, pane headers, the job actions, the size')
    verify_ui_scale(app)

    if len(sys.argv) > 1 and not sys.argv[1].startswith('--'):
        win.resize(1500, 900)
        pump(app, 0.5)
        win.grab().save(sys.argv[1])
        print(f'  screenshot: {sys.argv[1]}')
    win.close()
    pump(app, 0.2)
    shutil.rmtree(TEMP, ignore_errors=True)

    failed = [name for name, ok, _ in _checks if not ok]
    print(f"\n{len(_checks) - len(failed)}/{len(_checks)} checks passed")
    print(json.dumps({'failed': failed}))
    return 1 if failed else 0


if __name__ == '__main__':
    sys.exit(main())
