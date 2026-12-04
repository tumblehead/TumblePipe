"""The Farm Manager window: local and farm jobs, their tasks, progress, logs and errors.

Lists this machine's local farm (``farm.local``) and the Deadline farm side
by side, a batch per row with its jobs under it. Selecting a job shows its
details (what it renders with, its frames and scheduling, its times, its
outputs) and its tasks, each with its render time; selecting a task shows
its log — the local task's log file, followed while it renders, or the
task's Deadline reports. While this machine renders, the footer and the
details show its CPU, memory and GPU (``machine``).

Threads: the local queue is small files on this machine and is read on the
GUI thread once a second. Everything Deadline (``deadline_jobs``: a
``deadlinecommand`` per call, a second or more each), a job's context.json
(on the project share) and the machine's load (``nvidia-smi``, a process
walk) run on worker threads; their results are picked up by a timer on the
GUI thread, so no Qt object is ever touched off it (*Qt and threads* in
docs/development.md).
"""

from __future__ import annotations

import logging
from collections.abc import Callable
from concurrent.futures import Future, ThreadPoolExecutor
from pathlib import Path

from PySide6.QtCore import QRect, QSize, Qt, QTimer
from PySide6.QtGui import QAction, QBrush, QColor, QFont, QIcon, QKeySequence, QPainter, QPixmap
from PySide6.QtWidgets import (
    QAbstractItemView, QApplication, QCheckBox, QComboBox, QFrame, QHBoxLayout, QHeaderView,
    QInputDialog, QLabel, QLineEdit, QMenu, QMessageBox, QPlainTextEdit, QPushButton,
    QSpinBox, QSplitter, QStyle, QStyledItemDelegate, QStyleOptionViewItem, QTreeWidget,
    QTreeWidgetItem, QVBoxLayout, QWidget,
)

from tumbletrove.asset_browser.core.theme import (
    ACCENT, BG_DARK, BG_DARKEST, BG_LIGHT, BORDER, DANGER, FONT_FAMILY,
    TEXT_DIM, TEXT_PRIMARY, TEXT_SECONDARY, WARNING, scaled,
)

from tumblepipe.farm.local import queue, runner
from tumblepipe.farm.manager import (
    cleanup, deadline_jobs, frames_preview, machine, priority, render_again, rows, sources, workers,
)
from tumblepipe.farm.manager import layout as panel_layout
from tumblepipe.farm.manager.workers_panel import WorkerListDialog, WorkersPanel
from tumblepipe.util import desktop, value_ladder_qt

log = logging.getLogger(__name__)

LOCAL_INTERVAL_MS = 1000
FARM_INTERVAL_MS = 8000
FUTURES_INTERVAL_MS = 150
# The machine's load is sampled only while the local runner works.
MACHINE_INTERVAL_MS = 2000
# The farm's workers are read only while the Workers panel is shown (#144):
# a GetSlave per worker, so less often than the jobs.
WORKERS_INTERVAL_MS = 15000

# Deadline's own key for a task's output folder (#146).
OPEN_OUTPUT_SHORTCUT = 'Ctrl+O'
# The panel toggles' icons (the asset browser's Lucide set), by panel.
PANEL_ICONS = {
    panel_layout.DETAILS: 'panel-right',
    panel_layout.TASKS: 'list-todo',
    panel_layout.LOG: 'message-square',
    panel_layout.WORKERS: 'network',
}

# Finished work recedes so failed and live work stand out: a list is mostly
# completed jobs, and a wall of bright green bars hid the one red row.
# Failed is red, as Houdini's errors are; the Errors count stays amber,
# since a job that completed after a retried task did not fail.
STATUS_COLOURS = {
    queue.COMPLETED: '#4f8f7a',
    queue.FAILED: DANGER,
    queue.RENDERING: '#7fb2f0',
    queue.QUEUED: TEXT_SECONDARY,
    queue.PENDING: '#b8a860',
    queue.SUSPENDED: '#b48ad8',
    queue.CANCELLED: TEXT_DIM,
    rows.UNKNOWN: TEXT_DIM,
}
# What each state means, under the pointer on the legend.
STATUS_TIPS = {
    queue.RENDERING: 'A task is rendering',
    queue.QUEUED: 'Waiting for a worker',
    queue.PENDING: 'Waiting on another job to finish',
    queue.SUSPENDED: 'Paused: Resume runs it again',
    queue.FAILED: 'A task failed: select it to read the error',
    queue.COMPLETED: 'Done',
    queue.CANCELLED: 'Stopped before it finished',
}
WHERE = {rows.LOCAL: 'This machine', rows.FARM: 'Farm'}

# Every size from here on is at Houdini's UI scale 1 and goes through the
# theme's `scaled` where it is used, when the window is built: Houdini runs
# Qt at devicePixelRatio 1 and scales only its own widgets, so a bare pixel
# stayed 1x beside 2x text ("Statu", "Retry faile" at HOUDINI_UISCALE=200).
# The status dot before each row's name, and the legend's.
DOT_SIZE = 10
# The headers above the task list and the log share a height, so the two
# panes start on the same line whether or not a header holds buttons: this,
# or the tallest widget in them (Open log file) when that is taller.
PANE_HEADER_HEIGHT = 30
# The text the window's stylesheet sets: the theme's FONT_BODY before its
# scale, scaled when the window is built.
BODY_FONT_PX = 14
# The job list's Progress column; the details' key column and least width.
PROGRESS_WIDTH = 140
DETAILS_KEY_WIDTH = 128
DETAILS_MIN_WIDTH = 260

# Job tree columns.
NAME, WHERE_COL, STATUS, PROGRESS, TASKS, ERRORS, PRIORITY, USER, SUBMITTED = range(9)
JOB_HEADERS = ['Job', 'Where', 'Status', 'Progress', 'Tasks', 'Errors', 'Priority', 'User',
               'Submitted']
# Task tree columns.
(T_TASK, T_FRAMES, T_STATUS, T_PROGRESS, T_WORKER, T_STARTED, T_FINISHED, T_TIME,
 T_ERROR) = range(9)
TASK_HEADERS = ['Task', 'Frames', 'Status', 'Progress', 'Worker', 'Started', 'Finished',
                'Render time', 'Error']
# The task list's fixed columns, narrow enough that the Error column, the
# one worth reading, keeps the spare width instead of scrolling off the side.
TASK_WIDTHS = {T_TASK: 44, T_FRAMES: 84, T_STATUS: 80, T_PROGRESS: 90, T_WORKER: 90,
               T_STARTED: 96, T_FINISHED: 96, T_TIME: 90}
# Details columns.
D_KEY, D_VALUE = range(2)

KEY_ROLE = Qt.UserRole
PROGRESS_ROLE = Qt.UserRole + 1
FINISHED_ROLE = Qt.UserRole + 2
PATH_ROLE = Qt.UserRole + 3
# The value a job or batch row's priority editor starts at (``priority.start_value``).
PRIORITY_ROLE = Qt.UserRole + 4

# Labels of the actions, by command; which are offered depends on the source.
ACTION_LABELS = {
    'suspend': 'Suspend', 'resume': 'Resume', 'retry': 'Retry failed',
    'requeue': 'Requeue', 'cancel': 'Cancel', 'remove': 'Remove', 'delete': 'Delete',
}

# The Clean up menu (``cleanup``): what each item is called, what it says
# under the pointer, and the word its confirmation uses.
CLEANUP_ITEMS = (
    (cleanup.COMPLETED, 'Remove completed',
     'The listed batches whose every job completed'),
    (cleanup.FAILED, 'Remove failed',
     'The listed batches that ended with a failed job (on this machine, a cancelled one too)'),
    (cleanup.FINISHED, 'Remove completed and failed',
     'The listed batches whose every job has ended'),
    (cleanup.SUPERSEDED, 'Remove superseded',
     'Older finished runs of the same work on the same entity: the newest of each stays'),
)
CLEANUP_WORDS = {
    cleanup.COMPLETED: 'completed', cleanup.FAILED: 'failed',
    cleanup.FINISHED: 'finished', cleanup.SUPERSEDED: 'superseded',
}
# Batch names a confirmation lists per side before "… and N more".
_CONFIRM_NAMES = 12

# A splitter handle's line: the grey of the header rules and a hovered
# scrollbar, lighter than the panels' borders so it stands out from them.
_HANDLE = '#4a4a4a'


def _handle_line(axis: str, colour: str) -> str:
    """A splitter handle's fill: a 1px `colour` line across the middle of its
    7px, the background either side, so the handle shows where to grab
    (one the colour of the background could not be found). `axis` is the
    one the handle is thin along: 'y' for a vertical splitter's."""
    end = 'x2:0, y2:1' if axis == 'y' else 'x2:1, y2:0'
    return (
        f"qlineargradient(x1:0, y1:0, {end}, stop:0 {BG_DARKEST}, stop:0.42 {BG_DARKEST},"
        f" stop:0.43 {colour}, stop:0.57 {colour}, stop:0.58 {BG_DARKEST}, stop:1 {BG_DARKEST})"
    )


def _style() -> str:
    """The window's stylesheet, its sizes in Houdini's UI scale as it is when
    the window is built (`scaled`); borders stay hairlines."""
    s = scaled
    return f"""
QWidget {{
    background-color: {BG_DARKEST};
    color: {TEXT_PRIMARY};
    font-family: "{FONT_FAMILY}";
    font-size: {s(BODY_FONT_PX)}px;
}}
QTreeWidget, QPlainTextEdit {{
    background-color: {BG_DARKEST};
    border: 1px solid {BORDER};
    border-radius: {s(6)}px;
    alternate-background-color: #1f1f1f;
    outline: none;
}}
QTreeWidget::item:selected {{ background-color: #2f3f55; }}
QHeaderView::section {{
    background-color: #262626;
    color: {TEXT_SECONDARY};
    border: none;
    border-bottom: 1px solid #4a4a4a;
    border-right: 1px solid #3a3a3a;
    padding: {s(4)}px {s(8)}px;
}}
QPushButton {{
    background-color: {BG_DARK};
    border: 1px solid {BORDER};
    border-radius: {s(4)}px;
    padding: {s(5)}px {s(14)}px;
}}
QPushButton:hover {{ border-color: {ACCENT}; }}
QPushButton:disabled {{ color: #5a5a5a; border-color: #2e2e2e; }}
QPushButton::menu-indicator {{ image: none; width: 0; }}
QLineEdit, QComboBox {{
    background-color: {BG_DARK};
    border: 1px solid {BORDER};
    border-radius: {s(4)}px;
    padding: {s(4)}px {s(8)}px;
}}
QComboBox::drop-down {{ border: none; width: {s(16)}px; }}
QComboBox QAbstractItemView {{ background-color: {BG_DARK}; border: 1px solid {BORDER}; }}
QSplitter::handle:vertical {{ height: {s(7)}px; background: {_handle_line('y', _HANDLE)}; }}
QSplitter::handle:horizontal {{ width: {s(7)}px; background: {_handle_line('x', _HANDLE)}; }}
QSplitter::handle:vertical:hover, QSplitter::handle:vertical:pressed {{
    background: {_handle_line('y', ACCENT)};
}}
QSplitter::handle:horizontal:hover, QSplitter::handle:horizontal:pressed {{
    background: {_handle_line('x', ACCENT)};
}}
QPlainTextEdit {{ padding: {s(4)}px; }}
QScrollBar:vertical {{ background: transparent; width: {s(10)}px; margin: 0; }}
QScrollBar:horizontal {{ background: transparent; height: {s(10)}px; margin: 0; }}
QScrollBar::handle {{ background-color: {BG_LIGHT}; border-radius: {s(4)}px; margin: {s(2)}px; }}
QScrollBar::handle:hover {{ background-color: #4a4a4a; }}
QScrollBar::handle:vertical {{ min-height: {s(30)}px; }}
QScrollBar::handle:horizontal {{ min-width: {s(30)}px; }}
QScrollBar::add-line, QScrollBar::sub-line {{ width: 0; height: 0; border: none; }}
QScrollBar::add-page, QScrollBar::sub-page {{ background: none; }}
QMenu {{
    background-color: {BG_DARK};
    border: 1px solid {BORDER};
    padding: {s(4)}px 0;
}}
QMenu::item {{ padding: {s(5)}px {s(22)}px {s(5)}px {s(14)}px; }}
QMenu::item:selected {{ background-color: #2f3f55; }}
QMenu::item:disabled {{ color: #5a5a5a; }}
QMenu::separator {{ height: 1px; background: {BORDER}; margin: {s(4)}px {s(8)}px; }}
"""

# Cancel, Remove and Delete stop or throw away work: red under the pointer,
# as the Entity Editor's Retire is.
_DANGER_BUTTON_STYLE = f'QPushButton:hover {{ color: {DANGER}; border-color: {DANGER}; }}'
_MESSAGE_STYLE = f'color: {TEXT_PRIMARY};'
# The preview-frames notice (#75): a band above the jobs in the accent's
# colour, and the job it is about tinted with it until looked at.
def _notice_style() -> str:
    return f"""
QFrame#previewNotice {{
    background-color: {BG_LIGHT};
    border: 1px solid {ACCENT};
    border-radius: {scaled(4)}px;
}}
QFrame#previewNotice QLabel {{ background: transparent; }}
"""
_HIGHLIGHT = QColor(ACCENT)
_HIGHLIGHT.setAlpha(60)
_ERROR_MESSAGE_STYLE = f'color: {DANGER};'
# The Filters button while a folded filter is away from its default (#145).
_CHANGED_FILTERS_STYLE = f'QPushButton {{ color: {ACCENT}; border-color: {ACCENT}; }}'
_PANE_LABEL_STYLE = f'color: {TEXT_SECONDARY};'
# What an empty pane asks for.
_NO_JOB = 'Select a job to see its tasks'
_NO_TASK = 'Select a task to see its log'
_NO_DETAILS = 'Select a job to see its details'
# Where the details pane puts the machine's load: after what renders the job.
_MACHINE_SECTION = 'This machine'


def _show_handles(splitter: QSplitter) -> None:
    """Let `splitter`'s handles light up under the mouse: _style() draws each
    as a 1px line with 3px to grab either side, highlighted on hover, which
    Qt reports to a handle only with WA_Hover set."""
    for index in range(1, splitter.count()):
        splitter.handle(index).setAttribute(Qt.WA_Hover, True)


def _when(iso: str) -> str:
    """``Today 14:03``, ``Oct 29 14:03``: see :func:`rows.when_text`."""
    return rows.when_text(iso)


def _is_finished(status: str) -> bool:
    return status in rows.FINISHED


def status_colour(status: str) -> str:
    return STATUS_COLOURS.get(status, TEXT_SECONDARY)


_DOTS: dict[tuple[str, int], QIcon] = {}


def dot_pixmap(colour: str, size: int) -> QPixmap:
    """A dot in `colour`, `size` pixels across (already scaled), with a
    pixel clear around it."""
    ratio = QApplication.instance().devicePixelRatio() if QApplication.instance() else 1.0
    pixmap = QPixmap(int(size * ratio), int(size * ratio))
    pixmap.setDevicePixelRatio(ratio)
    pixmap.fill(Qt.transparent)
    painter = QPainter(pixmap)
    painter.setRenderHint(QPainter.Antialiasing)
    painter.setPen(Qt.NoPen)
    painter.setBrush(QColor(colour))
    painter.drawEllipse(1, 1, size - 2, size - 2)
    painter.end()
    return pixmap


def _dot_pixmap(status: str) -> QPixmap:
    return dot_pixmap(status_colour(status), scaled(DOT_SIZE))


def status_dot(status: str) -> QIcon:
    """A dot in the state's colour, drawn once per state (and UI scale)."""
    key = (status, scaled(DOT_SIZE))
    icon = _DOTS.get(key)
    if icon is None:
        icon = _DOTS[key] = QIcon(_dot_pixmap(status))
    return icon


def _available_size(parent: QWidget | None) -> tuple[int, int] | None:
    """The free area (the taskbar left out) of the screen the window opens
    on: its parent's (Houdini's main window), else the one under the
    pointer, else the primary; None without a screen."""
    from PySide6.QtGui import QCursor, QGuiApplication
    screen = None
    if parent is not None:
        screen = parent.screen()
    if screen is None:
        screen = QGuiApplication.screenAt(QCursor.pos()) or QGuiApplication.primaryScreen()
    if screen is None:
        return None
    area = screen.availableGeometry()
    return area.width(), area.height()


def default_window_sizes(available: tuple[int, int] | None,
                         ) -> tuple[tuple[int, int], tuple[int, int]]:
    """``(minimum, default)``: the window's least and first size in
    Houdini's UI scale, each fitted to ``available`` (``panel_layout.fit_to_screen``)
    when the screen is known."""
    minimum = tuple(scaled(side) for side in panel_layout.MINIMUM_SIZE)
    default = tuple(scaled(side) for side in panel_layout.DEFAULT_SIZE)
    if available is None:
        return minimum, default
    margin = scaled(panel_layout.SCREEN_MARGIN)
    return (panel_layout.fit_to_screen(minimum, available, margin),
            panel_layout.fit_to_screen(default, available, margin))


def pane_header_height(heads: list[QWidget]) -> int:
    """The height the panes' headers share: ``PANE_HEADER_HEIGHT`` scaled,
    or the tallest widget in any of them when taller (Open log file was cut
    off at 2x), hidden ones too (the log's report list shows later)."""
    tallest = max(
        (child.sizeHint().height() for head in heads
         for child in head.children() if isinstance(child, QWidget)),
        default=0,
    )
    return max(scaled(PANE_HEADER_HEIGHT), tallest)


def item_icon_size() -> QSize:
    """The trees' icon size (their status dots): Qt's 16 px, scaled."""
    side = scaled(16)
    return QSize(side, side)


def _icon_toggle(icon_name: str, tooltip: str, checked: bool) -> QPushButton:
    """A checkable ghost button whose icon turns the accent colour when
    checked: the asset browser's panel toggles (``_make_icon_toggle``)."""
    from tumbletrove.asset_browser.core.icons import icon as make_icon
    from tumbletrove.asset_browser.core.theme import BUTTON_GHOST_STYLE

    icon_size = scaled(20)
    button = QPushButton()
    button.setToolTip(tooltip)
    button.setFixedSize(scaled(30), scaled(30))
    button.setCheckable(True)
    button.setChecked(checked)
    button.setStyleSheet(BUTTON_GHOST_STYLE)

    def refresh_icon() -> None:
        button.setIcon(make_icon(icon_name, icon_size, ACCENT if button.isChecked() else TEXT_SECONDARY))

    button.setIconSize(QSize(icon_size, icon_size))
    button.toggled.connect(lambda _on: refresh_icon())
    refresh_icon()
    return button


def _jobs(count: int) -> str:
    return f"{count} job{'' if count == 1 else 's'}"


def _batches(count: int) -> str:
    return f"{count} batch{'' if count == 1 else 'es'}"


def _first_lines(lines: list[str]) -> list[str]:
    """A confirmation's list: its first ``_CONFIRM_NAMES`` lines, then how many more."""
    shown = lines[:_CONFIRM_NAMES]
    if len(lines) > _CONFIRM_NAMES:
        shown.append(f'  … and {len(lines) - _CONFIRM_NAMES} more')
    return shown


def _removal_lines(removals: list[cleanup.Removal]) -> list[str]:
    """A confirmation's list of batches: name and submit time, the first few."""
    lines = []
    for removal in removals:
        when = _when(min(job.submitted for job in removal.jobs))
        lines.append(f'  {removal.title} · {when}' if when else f'  {removal.title}')
    return _first_lines(lines)


class ProgressDelegate(QStyledItemDelegate):
    """A bar behind the progress text, coloured by the row's state.

    The cell's own background (alternate rows, the selection) is drawn
    first, so a selected row stays highlighted across this column too.
    Finished rows get a faint bar: only live and failed work is loud.
    """

    def createEditor(self, parent, option, index):
        return None  # A farm row is editable for its Priority cell only.

    def paint(self, painter: QPainter, option, index) -> None:
        value = index.data(PROGRESS_ROLE)
        if value is None:
            super().paint(painter, option, index)
            return
        background = QStyleOptionViewItem(option)
        self.initStyleOption(background, index)
        background.text = ''
        widget = option.widget
        style = widget.style() if widget is not None else QApplication.style()
        style.drawControl(QStyle.CE_ItemViewItem, background, painter, widget)

        painter.save()
        painter.setRenderHint(QPainter.Antialiasing)
        pad_x, pad_y, radius = scaled(6), scaled(5), scaled(3)
        rect = option.rect.adjusted(pad_x, pad_y, -pad_x, -pad_y)
        painter.setPen(Qt.NoPen)
        painter.setBrush(QColor(255, 255, 255, 14))
        painter.drawRoundedRect(rect, radius, radius)
        colour = index.data(Qt.ForegroundRole)
        fill = QColor(colour.color() if hasattr(colour, 'color') else ACCENT)
        finished = bool(index.data(FINISHED_ROLE))
        fill.setAlpha(70 if finished else 170)
        width = int(rect.width() * max(0.0, min(100.0, float(value))) / 100)
        if width > 0:
            painter.setBrush(fill)
            painter.drawRoundedRect(QRect(rect.x(), rect.y(), width, rect.height()), radius, radius)
        painter.setPen(QColor(TEXT_SECONDARY if finished else TEXT_PRIMARY))
        # The text gets the row's full height; the bar's would clip it.
        painter.drawText(option.rect, Qt.AlignCenter, index.data(Qt.DisplayRole) or '')
        painter.restore()


class ReadOnlyDelegate(QStyledItemDelegate):
    """The job list's cells are not edited, but for Priority."""

    def createEditor(self, parent, option, index):
        return None


class PriorityDelegate(QStyledItemDelegate):
    """The Priority cell of a farm job or batch, edited with a spin box
    (double-click it). The value is not written into the cell: ``commit``
    sets it on Deadline and the next read of the farm shows it."""

    def __init__(self, parent, commit) -> None:
        super().__init__(parent)
        self._commit = commit

    def createEditor(self, parent, option, index):
        editor = QSpinBox(parent)
        editor.setRange(priority.MIN_PRIORITY, priority.MAX_PRIORITY)
        editor.setToolTip(priority.TOOLTIP)
        editor.setFrame(False)
        value_ladder_qt.install(editor, default=50)
        return editor

    def setEditorData(self, editor, index) -> None:
        value = index.data(PRIORITY_ROLE)
        editor.setValue(int(value) if value is not None else 50)
        editor.selectAll()
        # Only a value the user changed is sent: leaving a mixed batch's
        # editor untouched must not level its jobs to the value it showed.
        editor.setProperty('touched', False)
        editor.valueChanged.connect(lambda _value, e=editor: e.setProperty('touched', True))

    def setModelData(self, editor, model, index) -> None:
        editor.interpretText()
        if editor.property('touched'):
            self._commit(index, editor.value())


class ManagerWindow(QWidget):
    """The Farm Manager.

    Args:
        source: ``'local'`` or ``'farm'`` to open showing only that source;
            None shows both.
    """

    def __init__(self, parent: QWidget | None = None, source: str | None = None) -> None:
        super().__init__(parent, Qt.Window)
        self.setAttribute(Qt.WA_DeleteOnClose)
        self.setWindowTitle('Farm Manager')
        # Its sizes grow with Houdini's UI scale (at 2x the job actions need
        # some 2200 px), held to the screen it opens on (panel_layout).
        minimum, default = default_window_sizes(_available_size(parent))
        self.setMinimumSize(*minimum)
        self.resize(*default)
        self.setStyleSheet(_style())

        self._root = queue.root()
        self._executor = ThreadPoolExecutor(max_workers=3, thread_name_prefix='farm-manager')
        # Each background call with what to do on the GUI thread when it
        # returns and when it raises (:meth:`_submit`).
        self._futures: dict[Future, tuple[Callable, Callable]] = {}
        # Set on close: the executor is shut down, and the teardown's own
        # signals (the Show combo emptied by release_kept_references) must
        # neither reload the trees nor ask the farm.
        self._closed = False
        self._local_rows: list[rows.JobRow] = []
        self._local_problems: list[str] = []
        self._farm_rows: list[rows.JobRow] = []
        self._farm_error: str | None = None
        self._farm_updated: str | None = None
        self._farm_loading = False
        self._farm_available = True
        self._job_items: dict[str, QTreeWidgetItem] = {}
        self._batch_items: dict[str, QTreeWidgetItem] = {}
        self._rows_by_id: dict[str, rows.JobRow] = {}
        self._current_job: rows.JobRow | None = None
        self._tasks: list[rows.TaskRow] = []
        self._task_items: dict[int, QTreeWidgetItem] = {}
        self._log_key: tuple | None = None
        self._log_offset = 0
        self._reports: list = []
        # Job context.json files by job id ({} when unreadable), and those being read.
        self._contexts: dict[str, dict] = {}
        # Why a farm job failed (rows.job_failure_text), for its tasks
        # Deadline failed with it (#46); None while being read.
        self._job_failures: dict[str, str | None] = {}
        self._contexts_loading: set[str] = set()
        self._detail_layout: list | None = None
        self._detail_items: list[tuple[QTreeWidgetItem, rows.Detail]] = []
        self._sampler = machine.Sampler()
        self._machine_stats: machine.MachineStats | None = None
        self._machine_loading = False
        self._runner_working = False
        # Preview frames ready (#75): the ids already told about (None until
        # the first read, which only takes note: what was ready before the
        # window opened is not news), the notices not yet dismissed, oldest
        # first, and the jobs tinted until looked at.
        self._seen_previews: set[str] | None = None
        self._notices: list[rows.JobRow] = []
        self._highlighted: set[str] = set()
        # A job asked for (select_job) before its row has been read: chosen
        # as soon as a refresh brings it in.
        self._pending_select: str | None = None
        # The project's priority presets for Set priority (read once, off
        # the GUI thread; none outside a project).
        self._presets: list[priority.Preset] = []
        # The farm's workers (#144), read while the Workers panel shows;
        # None until the first read.
        self._worker_rows: list[workers.WorkerRow] | None = None
        self._workers_loading = False
        # What the artist left of the layout (#145): panels and the filters' fold.
        self._remembered = _load_layout()

        self._user, self._project = _identity()
        self._default_filters = panel_layout.default_filters(self._user, self._project)

        # Open output folder (#146): one action, so Ctrl+O, the button and
        # the right-click menus are enabled together; Deadline's key for it.
        self._open_output_action = QAction('Open output folder', self)
        self._open_output_action.setShortcut(QKeySequence(OPEN_OUTPUT_SHORTCUT))
        self._open_output_action.setShortcutContext(Qt.WindowShortcut)
        self._open_output_action.triggered.connect(self._on_open_output)
        self.addAction(self._open_output_action)

        root = QVBoxLayout(self)
        root.setContentsMargins(scaled(12), scaled(12), scaled(12), scaled(10))
        root.setSpacing(scaled(8))
        root.addLayout(self._build_toolbar())
        root.addWidget(self._build_filters(source))
        root.addWidget(self._build_notice())

        splitter = QSplitter(Qt.Vertical)
        splitter.setChildrenCollapsible(False)
        # Jobs on the left, the selected job's details beside them, as the
        # Deadline Monitor's job panel sits beside its job list.
        top = QSplitter(Qt.Horizontal)
        top.setChildrenCollapsible(False)
        jobs_panel = QWidget()
        top_layout = QVBoxLayout(jobs_panel)
        top_layout.setContentsMargins(0, 0, 0, 0)
        top_layout.setSpacing(scaled(6))
        self._jobs = self._build_jobs_tree()
        top_layout.addWidget(self._jobs, 1)
        top_layout.addLayout(self._build_actions())
        top.addWidget(jobs_panel)
        top.addWidget(self._build_details())
        top.setStretchFactor(0, 1)
        top.setSizes([scaled(1000), scaled(380)])
        splitter.addWidget(top)

        bottom = QSplitter(Qt.Horizontal)
        bottom.setChildrenCollapsible(False)
        tasks_panel = self._build_tasks_tree()
        log_panel = self._build_log_panel()
        bottom.addWidget(tasks_panel)
        bottom.addWidget(log_panel)
        bottom.setSizes([scaled(700), scaled(700)])
        splitter.addWidget(bottom)
        # The farm's workers, under the rest, across the window (#144).
        self._workers_panel = WorkersPanel(scaled(PANE_HEADER_HEIGHT), _PANE_LABEL_STYLE)
        splitter.addWidget(self._workers_panel)
        splitter.setSizes([scaled(460), scaled(380), scaled(260)])
        # Each handle is drawn as a line that lights up under the mouse
        # (_style()): a handle the colour of the background could not be found.
        for each in (splitter, top, bottom):
            _show_handles(each)
        root.addWidget(splitter, 1)
        # In the window, so its stylesheet sizes the headers' buttons.
        self._pane_heads = [self._tasks_head, self._log_head, self._workers_panel.head]
        height = pane_header_height(self._pane_heads)
        for head in self._pane_heads:
            head.setFixedHeight(height)
        self._bottom_splitter = bottom
        self._panels = {
            panel_layout.DETAILS: self._details,
            panel_layout.TASKS: tasks_panel,
            panel_layout.LOG: log_panel,
            panel_layout.WORKERS: self._workers_panel,
        }
        for panel, shown in panel_layout.panels_shown(self._remembered).items():
            self._show_panel(panel, shown)
        self._update_filters_button()
        root.addLayout(self._build_legend())

        # The footer: where both farms stand on the left, refreshed every
        # second; on the right the last action's answer, which stays until
        # the next one (it used to share the left label and was overwritten
        # within a second).
        footer = QHBoxLayout()
        footer.setSpacing(scaled(16))
        self._status = QLabel()
        self._status.setStyleSheet(f'color: {TEXT_SECONDARY};')
        footer.addWidget(self._status, 1)
        self._message = QLabel()
        self._message.setAlignment(Qt.AlignRight | Qt.AlignVCenter)
        footer.addWidget(self._message)
        root.addLayout(footer)

        self._local_timer = QTimer(self, interval=LOCAL_INTERVAL_MS, timeout=self._refresh_local)
        self._farm_timer = QTimer(self, interval=FARM_INTERVAL_MS, timeout=self._refresh_farm)
        self._futures_timer = QTimer(self, interval=FUTURES_INTERVAL_MS, timeout=self._poll_futures)
        self._machine_timer = QTimer(self, interval=MACHINE_INTERVAL_MS, timeout=self._refresh_machine)
        self._workers_timer = QTimer(self, interval=WORKERS_INTERVAL_MS, timeout=self._refresh_workers)
        self._workers_timer.start()
        self._local_timer.start()
        self._farm_timer.start()
        self._futures_timer.start()
        self._machine_timer.start()
        self._refresh_local()
        self._refresh_farm()
        self._refresh_workers()
        self._submit(_load_presets, on_done=self._presets_read, on_failed=self._presets_failed)
        self._update_actions()

    # ── building ──────────────────────────────────────────

    def _build_toolbar(self) -> QHBoxLayout:
        """The top row (#145): the Filters button, the name filter, Refresh
        and Clean up, then a toggle per panel, as the asset browser's
        toolbar has. The filters themselves fold away under the button
        (:meth:`_build_filters`)."""
        bar = QHBoxLayout()
        bar.setSpacing(scaled(8))
        self._filters_button = QPushButton(panel_layout.filters_button_text([]))
        self._filters_button.setCheckable(True)
        self._filters_button.setChecked(panel_layout.filters_open(self._remembered))
        self._filters_button.toggled.connect(self._on_filters_toggled)
        bar.addWidget(self._filters_button)

        self._search = QLineEdit()
        self._search.setPlaceholderText('Filter by name…')
        self._search.setClearButtonEnabled(True)
        self._search.textChanged.connect(self._on_filters_changed)
        bar.addWidget(self._search, 1)

        refresh = QPushButton('Refresh')
        refresh.clicked.connect(self._refresh_all)
        bar.addWidget(refresh)
        bar.addWidget(self._build_cleanup())
        bar.addSpacing(scaled(10))
        shown = panel_layout.panels_shown(self._remembered)
        self._panel_buttons: dict[str, QPushButton] = {}
        for panel in panel_layout.PANELS:
            button = _icon_toggle(PANEL_ICONS[panel], f'Show or hide {panel_layout.PANEL_LABELS[panel]}',
                                  shown[panel])
            button.toggled.connect(lambda on, p=panel: self._on_panel_toggled(p, on))
            bar.addWidget(button)
            self._panel_buttons[panel] = button
        return bar

    def _build_filters(self, source: str | None) -> QWidget:
        """The filters under the Filters button: folded unless the artist
        left them open (``panel_layout.filters_open``)."""
        row = QWidget()
        bar = QHBoxLayout(row)
        bar.setContentsMargins(0, 0, 0, 0)
        bar.setSpacing(scaled(10))
        bar.addWidget(QLabel('Show'))
        self._source = QComboBox()
        self._source.addItem('All jobs', None)
        self._source.addItem('This machine', rows.LOCAL)
        self._source.addItem('Render farm', rows.FARM)
        self._source.setCurrentIndex(max(0, self._source.findData(source)))
        self._source.currentIndexChanged.connect(self._on_filters_changed)
        bar.addWidget(self._source)

        self._mine = QCheckBox('Only mine')
        self._mine.setChecked(bool(self._user))
        self._mine.setEnabled(bool(self._user))
        self._mine.setToolTip(
            f'Only the jobs {self._user} submitted' if self._user
            else 'No pipeline user is set (TH_USER), so every user is shown'
        )
        self._mine.toggled.connect(self._on_filters_changed)
        bar.addWidget(self._mine)

        self._this_project = QCheckBox(f'Only {self._project}' if self._project else 'Only this project')
        self._this_project.setChecked(bool(self._project))
        self._this_project.setEnabled(bool(self._project))
        self._this_project.toggled.connect(self._on_filters_changed)
        bar.addWidget(self._this_project)

        self._hide_finished = QCheckBox('Hide finished')
        self._hide_finished.toggled.connect(self._on_filters_changed)
        bar.addWidget(self._hide_finished)

        self._reset_filters = QPushButton('Reset filters')
        self._reset_filters.setToolTip('Put every filter back to its default')
        self._reset_filters.clicked.connect(self._on_reset_filters)
        bar.addWidget(self._reset_filters)
        bar.addStretch(1)
        row.setVisible(self._filters_button.isChecked())
        self._filter_row = row
        return row

    def _build_notice(self) -> QFrame:
        """The preview-frames notice: hidden until a local job's preview
        frames are done. Non-modal; it stays until dismissed."""
        frame = QFrame()
        frame.setObjectName('previewNotice')
        frame.setStyleSheet(_notice_style())
        bar = QHBoxLayout(frame)
        bar.setContentsMargins(scaled(10), scaled(6), scaled(6), scaled(6))
        bar.setSpacing(scaled(8))
        self._notice_label = QLabel()
        self._notice_label.setTextInteractionFlags(Qt.TextSelectableByMouse)
        bar.addWidget(self._notice_label, 1)
        self._notice_play = QPushButton('Open in player')
        self._notice_play.setToolTip('Show the preview frames in Cinedex')
        self._notice_play.clicked.connect(self._on_notice_play)
        bar.addWidget(self._notice_play)
        self._notice_open = QPushButton('Open folder')
        self._notice_open.clicked.connect(self._on_notice_open)
        bar.addWidget(self._notice_open)
        self._notice_show = QPushButton('Show job')
        self._notice_show.setToolTip('Select the job in the list')
        self._notice_show.clicked.connect(self._on_notice_show)
        bar.addWidget(self._notice_show)
        self._notice_dismiss = QPushButton('Dismiss')
        self._notice_dismiss.clicked.connect(self._on_notice_dismiss)
        bar.addWidget(self._notice_dismiss)
        frame.hide()
        self._notice = frame
        return frame

    def _build_legend(self) -> QHBoxLayout:
        """What the dots before the rows' names mean, so the list reads at
        a glance without the Status column in view."""
        bar = QHBoxLayout()
        bar.setSpacing(scaled(14))
        self._legend: dict[str, QLabel] = {}
        for status in rows.LEGEND:
            entry = QHBoxLayout()
            entry.setSpacing(scaled(5))
            dot = QLabel()
            dot.setPixmap(_dot_pixmap(status))
            label = QLabel(status)
            label.setStyleSheet(f'color: {TEXT_SECONDARY};')
            for widget in (dot, label):
                widget.setToolTip(STATUS_TIPS.get(status, ''))
                entry.addWidget(widget)
            self._legend[status] = label
            bar.addLayout(entry)
        bar.addStretch(1)
        return bar

    def _build_cleanup(self) -> QPushButton:
        """The Clean up menu, beside the filters it acts through: each item
        removes finished batches of those the list shows (``cleanup``)."""
        button = QPushButton('Clean up ▾')
        button.setToolTip(
            'Remove finished batches of those listed: the filters above choose which. '
            'A batch goes only when every job of it has ended.'
        )
        menu = QMenu(button)
        menu.setToolTipsVisible(True)
        self._cleanup_actions = {}
        for kind, label, tip in CLEANUP_ITEMS:
            if kind == cleanup.SUPERSEDED:
                menu.addSeparator()
            action = menu.addAction(label, lambda k=kind: self._clean_up(k))
            action.setToolTip(tip)
            self._cleanup_actions[kind] = action
        menu.aboutToShow.connect(self._update_cleanup_menu)
        button.setMenu(menu)
        self._cleanup_button = button
        return button

    def _build_jobs_tree(self) -> QTreeWidget:
        tree = QTreeWidget()
        tree.setColumnCount(len(JOB_HEADERS))
        tree.setHeaderLabels(JOB_HEADERS)
        tree.setAlternatingRowColors(True)
        tree.setUniformRowHeights(True)
        tree.setIconSize(item_icon_size())  # The status dots, in the UI scale.
        tree.setSelectionMode(QAbstractItemView.ExtendedSelection)
        # Only a farm row's Priority cell edits, on a double-click: an edit
        # that opens takes the double-click, so a batch row does not fold.
        tree.setItemDelegate(ReadOnlyDelegate(tree))
        tree.setItemDelegateForColumn(PROGRESS, ProgressDelegate(tree))
        tree.setItemDelegateForColumn(PRIORITY, PriorityDelegate(tree, self._on_priority_edited))
        tree.setEditTriggers(QAbstractItemView.DoubleClicked)
        header = tree.header()
        header.setSectionResizeMode(NAME, QHeaderView.Stretch)
        # The short columns fit their text, whatever the font (#46: fixed
        # widths clipped "completed" and "Today 14:03" at 1600 px).
        for column in (WHERE_COL, STATUS, TASKS, ERRORS, PRIORITY, USER, SUBMITTED):
            header.setSectionResizeMode(column, QHeaderView.ResizeToContents)
        header.setSectionResizeMode(PROGRESS, QHeaderView.Interactive)
        tree.setColumnWidth(PROGRESS, scaled(PROGRESS_WIDTH))
        header.setStretchLastSection(False)
        tree.itemSelectionChanged.connect(self._on_job_selection)
        tree.setContextMenuPolicy(Qt.CustomContextMenu)
        tree.customContextMenuRequested.connect(self._on_job_menu)
        return tree

    def _build_details(self) -> QTreeWidget:
        """The selected job's properties, in sections, as the Monitor's job panel lists them."""
        tree = QTreeWidget()
        tree.setColumnCount(2)
        tree.setHeaderLabels(['Job details', ''])
        tree.setRootIsDecorated(False)
        tree.setItemsExpandable(False)
        tree.setUniformRowHeights(True)
        tree.setSelectionMode(QAbstractItemView.SingleSelection)
        tree.setColumnWidth(D_KEY, scaled(DETAILS_KEY_WIDTH))
        tree.header().setStretchLastSection(True)
        tree.setMinimumWidth(scaled(DETAILS_MIN_WIDTH))
        tree.setContextMenuPolicy(Qt.CustomContextMenu)
        tree.customContextMenuRequested.connect(self._on_details_menu)
        tree.itemDoubleClicked.connect(self._on_detail_double_clicked)
        self._details = tree
        self._show_details_placeholder()
        return tree

    def _build_actions(self) -> QHBoxLayout:
        bar = QHBoxLayout()
        bar.setSpacing(scaled(6))
        self._action_buttons: dict[str, QPushButton] = {}
        # Pause and continue, run again, stop for good: a gap between the
        # groups, and the last group red under the pointer.
        groups = (('suspend', 'resume'), ('retry', 'requeue'), ('cancel', 'remove', 'delete'))
        for position, group in enumerate(groups):
            if position:
                bar.addSpacing(scaled(18))
            for command in group:
                button = QPushButton(ACTION_LABELS[command])
                button.clicked.connect(lambda _checked=False, c=command: self._run_action(c))
                if group is groups[-1]:
                    button.setStyleSheet(_DANGER_BUTTON_STYLE)
                bar.addWidget(button)
                self._action_buttons[command] = button
        self._action_buttons['requeue'].setToolTip('Farm: render every task of the job again')
        self._action_buttons['remove'].setToolTip(
            'This machine: take the batch off the list (its outputs stay)'
        )
        self._action_buttons['delete'].setToolTip('Farm: delete the job from Deadline')
        bar.addStretch(1)
        self._open_job_dir = QPushButton('Open job folder')
        self._open_job_dir.clicked.connect(self._on_open_job_dir)
        bar.addWidget(self._open_job_dir)
        self._open_output = QPushButton('Open output folder')
        self._open_output.setToolTip(
            f'Open the folder the selected job writes to '
            f'({self._open_output_action.shortcut().toString(QKeySequence.NativeText)})'
        )
        self._open_output.clicked.connect(self._open_output_action.trigger)
        bar.addWidget(self._open_output)
        self._action_bar = bar
        return bar

    def _build_tasks_tree(self) -> QWidget:
        panel = QWidget()
        layout = QVBoxLayout(panel)
        layout.setContentsMargins(0, 0, 0, 0)
        layout.setSpacing(scaled(4))
        head = QWidget()
        self._tasks_head = head  # Its height: pane_header_height, once in the window.
        head_layout = QHBoxLayout(head)
        head_layout.setContentsMargins(0, 0, 0, 0)
        self._tasks_label = QLabel(_NO_JOB)
        self._tasks_label.setStyleSheet(_PANE_LABEL_STYLE)
        head_layout.addWidget(self._tasks_label)
        layout.addWidget(head)
        tree = QTreeWidget()
        tree.setColumnCount(len(TASK_HEADERS))
        tree.setHeaderLabels(TASK_HEADERS)
        tree.setRootIsDecorated(False)
        tree.setAlternatingRowColors(True)
        tree.setUniformRowHeights(True)
        tree.setIconSize(item_icon_size())
        tree.setItemDelegateForColumn(T_PROGRESS, ProgressDelegate(tree))
        # Several tasks at once for Render again (#92); the log shows the first.
        tree.setSelectionMode(QAbstractItemView.ExtendedSelection)
        header = tree.header()
        for column, width in TASK_WIDTHS.items():
            tree.setColumnWidth(column, scaled(width))
        header.setStretchLastSection(True)
        tree.itemSelectionChanged.connect(self._on_task_selection)
        tree.setContextMenuPolicy(Qt.CustomContextMenu)
        tree.customContextMenuRequested.connect(self._on_task_menu)
        layout.addWidget(tree, 1)
        self._task_tree = tree
        return panel

    def _build_log_panel(self) -> QWidget:
        panel = QWidget()
        layout = QVBoxLayout(panel)
        layout.setContentsMargins(0, 0, 0, 0)
        layout.setSpacing(scaled(4))
        head_widget = QWidget()
        self._log_head = head_widget  # Its height: as the tasks' header's.
        head = QHBoxLayout(head_widget)
        head.setContentsMargins(0, 0, 0, 0)
        self._log_label = QLabel('Log')
        self._log_label.setStyleSheet(_PANE_LABEL_STYLE)
        head.addWidget(self._log_label, 1)
        self._report_combo = QComboBox()
        self._report_combo.setVisible(False)
        self._report_combo.currentIndexChanged.connect(self._on_report_chosen)
        head.addWidget(self._report_combo, 2)
        self._follow = QCheckBox('Follow')
        self._follow.setChecked(True)
        self._follow.setToolTip('Keep the end of a rendering task\'s log in view')
        head.addWidget(self._follow)
        self._open_log = QPushButton('Open log file')
        self._open_log.clicked.connect(self._on_open_log)
        head.addWidget(self._open_log)
        layout.addWidget(head_widget)
        self._log = QPlainTextEdit()
        self._log.setReadOnly(True)
        self._log.setPlaceholderText(_NO_TASK)
        self._log.setLineWrapMode(QPlainTextEdit.NoWrap)
        self._log.setMaximumBlockCount(50000)
        mono = QFont('Consolas')
        mono.setStyleHint(QFont.Monospace)
        mono.setPointSize(9)
        self._log.setFont(mono)
        layout.addWidget(self._log, 1)
        return panel

    # ── refreshing ────────────────────────────────────────

    def _refresh_all(self) -> None:
        self._refresh_local()
        self._refresh_farm()

    def _refresh_local(self) -> None:
        try:
            self._local_rows, self._local_problems = rows.local_rows(self._root)
        except Exception as error:
            self._local_rows, self._local_problems = [], [str(error)]
        self._take_previews()
        self._sync_jobs()
        job = self._current_job
        if job is not None and job.source == rows.LOCAL:
            self._load_local_tasks(job)
        elif job is not None and self._tasks:
            # A farm job's tasks are read every few seconds; the render
            # time of the rendering ones still ticks every second.
            self._show_tasks(self._tasks)
        self._follow_local_log()
        self._update_status()
        self._update_details()

    # ── preview frames ready (#75) ───────────────────────

    def _take_previews(self) -> None:
        """Queue a notice for every local job whose preview frames became
        ready since the last read, and tint it."""
        if self._seen_previews is None:
            self._seen_previews = {row.id for row in self._local_rows if row.preview_ready}
            return
        fresh = rows.new_previews(self._local_rows, self._seen_previews)
        if not fresh:
            return
        self._seen_previews |= {row.id for row in fresh}
        self._notices.extend(fresh)
        self._highlighted |= {row.id for row in fresh}
        self._show_notice()

    def _show_notice(self) -> None:
        """Show the newest notice (the others wait behind it), or hide the band."""
        if not self._notices:
            self._notice.hide()
            return
        row = self._notices[-1]
        more = len(self._notices) - 1
        text = f'<b>Preview frames ready</b>&nbsp;&nbsp;{_html(row.preview_summary)}'
        if more:
            text += f'&nbsp;&nbsp;<span style="color:{TEXT_SECONDARY}">(+{more} more)</span>'
        self._notice_label.setText(text)
        self._notice_label.setToolTip(f'{row.batch}\n{row.preview_folder}')
        self._notice_play.setEnabled(bool(row.folder))
        self._notice_open.setEnabled(bool(row.preview_folder))
        self._notice_open.setToolTip(row.preview_folder or 'No folder is known for these frames')
        self._notice.show()

    def _on_notice_play(self) -> None:
        """Open the notice's batch's preview frames in Cinedex (``--frames``)."""
        if not self._notices:
            return
        folder = self._notices[-1].folder
        try:
            from tumblepipe.pipe import review_playlist
            review_playlist.open_preview_frames(Path(folder))
        except Exception as error:
            self._say(f'Cannot open the preview frames in the player: {error}', error=True)

    def _on_notice_open(self) -> None:
        if not self._notices:
            return
        folder = self._notices[-1].preview_folder
        try:
            desktop.open_in_file_browser(Path(folder))
        except Exception as error:
            self._say(f'Cannot open {folder}: {error}', error=True)

    def _on_notice_show(self) -> None:
        """Select the notice's job, bringing it into the list if a filter hid it."""
        if not self._notices:
            return
        if not self._select_now(self._notices[-1].id):
            self._say("That job is no longer on this machine's list", error=True)

    def select_job(self, job_id: str) -> None:
        """Select the job ``job_id`` (the Jobs popover's *Show in Jobs*),
        bringing it into the list if a filter hid it. A failed job opens at
        its error: its tasks load with the last failed one selected, and
        that task's log or reports below. A farm job not read yet is
        selected when the next read brings it in."""
        if not job_id:
            return
        self._pending_select = None
        if not self._select_now(job_id):
            self._pending_select = job_id
            if job_id not in self._rows_by_id and not job_id.startswith('local:'):
                self._refresh_farm()

    def _select_now(self, job_id: str) -> bool:
        """Select ``job_id``'s row now; ``False`` when it is not on the list."""
        if job_id not in self._job_items:
            # Hide finished, a search, the source, Only mine or Only this
            # project would keep the job out of the list. Only mine is on
            # whenever the user is known, so Cinedex's Show Farm Job on a
            # shot a colleague submitted opened on nothing until it was
            # cleared here too.
            widgets = (self._hide_finished, self._search, self._source,
                       self._mine, self._this_project)
            for widget in widgets:
                widget.blockSignals(True)
            self._hide_finished.setChecked(False)
            self._mine.setChecked(False)
            self._this_project.setChecked(False)
            self._search.clear()
            wanted = rows.LOCAL if job_id.startswith('local:') else rows.FARM
            if self._source.currentData() not in (None, wanted):
                self._source.setCurrentIndex(max(0, self._source.findData(None)))
            for widget in widgets:
                widget.blockSignals(False)
            self._sync_jobs()
        item = self._job_items.get(job_id)
        if item is None:
            return False
        if item.parent() is not None:
            item.parent().setExpanded(True)
        self._jobs.clearSelection()
        item.setSelected(True)
        self._jobs.setCurrentItem(item)
        self._jobs.scrollToItem(item)
        return True

    def selected_job_id(self) -> str:
        """The selected job's id ('' for none): what the verify scripts read."""
        return self._current_job.id if self._current_job is not None else ''

    def _on_notice_dismiss(self) -> None:
        if self._notices:
            self._unhighlight(self._notices.pop().id)
        self._show_notice()

    def _unhighlight(self, job_id: str) -> None:
        if job_id not in self._highlighted:
            return
        self._highlighted.discard(job_id)
        item = self._job_items.get(job_id)
        if item is not None:
            self._paint_highlight(item, False)

    def _paint_highlight(self, item: QTreeWidgetItem, on: bool) -> None:
        brush = QBrush(_HIGHLIGHT) if on else QBrush()
        for column in range(len(JOB_HEADERS)):
            item.setBackground(column, brush)

    def preview_notices(self) -> list[rows.JobRow]:
        """The preview notices not yet dismissed, oldest first."""
        return list(self._notices)

    def is_highlighted(self, job_id: str) -> bool:
        return job_id in self._highlighted

    def _refresh_machine(self) -> None:
        """Sample the machine's load on a worker thread, while the local runner works."""
        if self._machine_loading:
            return
        if not self._runner_working:
            if self._machine_stats is not None:
                self._machine_stats = None
                self._update_status()
                self._update_details()
            return
        job, task = self._current_job, None
        if job is not None and job.source == rows.LOCAL:
            task = next((t for t in self._tasks if t.status == queue.RENDERING and t.pid), None)
        self._machine_loading = True
        self._submit(self._sampler.sample, task.pid if task else 0,
                     on_done=self._machine_sampled, on_failed=self._machine_sample_failed)

    def _refresh_farm(self) -> None:
        if self._farm_loading or not self._farm_available:
            return
        if self._source.currentData() == rows.LOCAL:
            return
        self._farm_loading = True
        self._submit(deadline_jobs.fetch_jobs, on_done=self._farm_jobs_read, on_failed=self._farm_jobs_failed)
        job = self._current_job
        if job is not None and job.source == rows.FARM:
            self._load_farm_tasks(job.id)

    def _submit(self, func, *args, on_done: Callable, on_failed: Callable) -> None:
        """Run ``func(*args)`` on the pool; :meth:`_poll_futures` hands its
        result to ``on_done``, or what it raised to ``on_failed``, on the GUI
        thread. Only the call itself runs on the pool: no widget is touched
        there."""
        if self._closed:
            return
        self._futures[self._executor.submit(func, *args)] = (on_done, on_failed)

    def _poll_futures(self) -> None:
        for future in [f for f in self._futures if f.done()]:
            on_done, on_failed = self._futures.pop(future)
            try:
                result = future.result()
            except Exception as error:
                on_failed(error)
            else:
                on_done(result)

    # ── what the background calls hand back (GUI thread) ──

    def _farm_jobs_read(self, farm_rows: list[rows.JobRow]) -> None:
        self._farm_loading = False
        self._farm_rows, self._farm_error = farm_rows, None
        from datetime import datetime
        self._farm_updated = datetime.now().strftime('%H:%M:%S')
        self._sync_jobs()
        self._update_status()

    def _farm_jobs_failed(self, error: Exception) -> None:
        from tumblepipe.apps.deadline import DeadlineNotInstalled
        self._farm_loading = False
        self._farm_error = str(error)
        if isinstance(error, DeadlineNotInstalled):
            # No Deadline Client here: stop asking, the local farm still works.
            self._farm_available = False
            self._farm_rows = []
            self._sync_jobs()
        self._update_status()
        log.warning('Farm Manager: reading the farm failed', exc_info=error)

    def _load_farm_tasks(self, job_id: str) -> None:
        self._submit(
            deadline_jobs.fetch_tasks, job_id,
            on_done=lambda tasks: self._farm_tasks_read(job_id, tasks),
            on_failed=self._deadline_read_failed,
        )

    def _farm_tasks_read(self, job_id: str, tasks: list[rows.TaskRow]) -> None:
        job = self._current_job
        if job is not None and job.id == job_id:
            self._show_tasks(tasks)

    def _farm_reports_read(self, log_key: tuple, reports: list) -> None:
        if self._log_key == log_key:
            self._show_reports(reports)

    def _report_text_read(self, path: str, text: str) -> None:
        if self._report_combo.currentData() == path:
            self._set_log_text(text, follow=False)

    def _deadline_read_failed(self, error: Exception) -> None:
        """A farm job's tasks, reports or report text could not be read."""
        self._set_log_text(f'Could not read from Deadline: {error}', follow=False)
        log.warning('Farm Manager: reading from Deadline failed', exc_info=error)

    def _farm_control(self, command: str, ids: list[str]) -> None:
        """Send ``command`` to the farm jobs ``ids`` off the GUI thread."""
        self._submit(
            deadline_jobs.control, command, ids,
            on_done=lambda _output: self._farm_control_sent(command, len(ids)),
            on_failed=lambda error: self._farm_control_failed(command, error),
        )

    def _farm_control_sent(self, command: str, count: int) -> None:
        self._say(f'{ACTION_LABELS[command]} sent to the farm for {_jobs(count)}')
        self._refresh_farm()

    def _farm_control_failed(self, command: str, error: Exception) -> None:
        self._say(f'{ACTION_LABELS[command]} failed on the farm', error=True)
        QMessageBox.warning(self, 'Farm Manager', f'{ACTION_LABELS[command]} failed:\n\n{error}')
        log.warning('Farm Manager: %s failed on the farm', command, exc_info=error)

    def _farm_priority_set(self, value: int, count: int) -> None:
        self._say(f'Priority {value} set on {_jobs(count)} on the farm')
        self._refresh_farm()

    def _farm_priority_failed(self, value: int, error: Exception) -> None:
        self._say(f'Priority {value} not set on the farm', error=True)
        QMessageBox.warning(self, 'Farm Manager', f'Setting priority {value} failed:\n\n{error}')
        # Show what the farm has now, whatever part of it took.
        self._refresh_farm()

    def _presets_read(self, presets: list[priority.Preset]) -> None:
        self._presets = presets

    def _presets_failed(self, error: Exception) -> None:
        log.debug('Farm Manager: no priority presets (no project?)', exc_info=error)

    def _farm_cleanup_done(self, result: tuple[cleanup.Cleaned, int]) -> None:
        cleaned, skipped = result
        text = f'Clean-up: {_batches(cleaned.batches)} ({_jobs(cleaned.jobs)}) deleted from the farm'
        if skipped:
            text += f'; {skipped} left, no longer finished'
        if cleaned.error:
            self._say(f'{text}; the rest failed', error=True)
            QMessageBox.warning(self, 'Farm Manager', f'Clean-up stopped short:\n\n{cleaned.error}')
        else:
            self._say(text)
        self._refresh_farm()

    def _farm_cleanup_failed(self, error: Exception) -> None:
        self._say('Clean-up failed on the farm', error=True)
        QMessageBox.warning(self, 'Farm Manager', f'Clean-up failed:\n\n{error}')
        log.warning('Farm Manager: the clean-up failed on the farm', exc_info=error)

    def _run_here_failed(self, error: Exception) -> None:
        self._say('Run on this machine: not possible', error=True)
        QMessageBox.warning(self, 'Farm Manager', f'It cannot run on this machine:\n\n{error}')

    def _render_again_done(self, task_count: int, local: bool) -> None:
        if local:
            runner.ensure_running(self._root)
        self._say(f'{render_again.LABEL}: {task_count} task{"s" if task_count != 1 else ""} queued again')
        self._refresh_local()
        if self._farm_available:
            self._refresh_farm()

    def _render_again_failed(self, error: Exception, started: bool) -> None:
        """Planning (``started`` False) or carrying out Render again raised."""
        self._say(f'{render_again.LABEL}: not done', error=True)
        QMessageBox.warning(
            self, 'Farm Manager',
            f'{render_again.LABEL} stopped:\n\n{error}'
            + ('\n\nThe steps before it were done.' if started else ''),
        )

    def _job_failure_read(self, job_id: str, errors: list[tuple[str, str]]) -> None:
        self._set_job_failure(job_id, rows.job_failure_text(errors))

    def _job_failure_unreadable(self, job_id: str, error: Exception) -> None:
        self._set_job_failure(job_id, f"failed with its job (its errors could not be read: {error})")

    def _set_job_failure(self, job_id: str, text: str) -> None:
        self._job_failures[job_id] = text
        job = self._current_job
        if job is not None and job.id == job_id:
            self._show_tasks(self._tasks)

    def _job_context_read(self, job_id: str, context: dict) -> None:
        self._contexts_loading.discard(job_id)
        self._contexts[job_id] = context
        job = self._current_job
        if job is not None and job.id == job_id:
            self._update_details()

    def _job_context_failed(self, job_id: str, error: Exception) -> None:
        self._contexts_loading.discard(job_id)
        self._contexts[job_id] = {}
        log.debug('Farm Manager: reading the context of %s failed', job_id, exc_info=error)

    def _machine_sampled(self, stats) -> None:
        self._machine_loading = False
        self._machine_stats = stats if self._runner_working else None
        self._update_status()
        self._update_details()

    def _machine_sample_failed(self, error: Exception) -> None:
        self._machine_loading = False
        self._machine_stats = None
        log.debug('Farm Manager: sampling this machine failed', exc_info=error)

    def _update_status(self) -> None:
        parts = []
        working = runner.is_running(self._root)
        if working and not self._runner_working:
            self._runner_working = True
            self._refresh_machine()
        self._runner_working = working
        local_count = len(self._local_rows)
        here = f"This machine: {'rendering' if working else 'idle'} · {local_count} job{'' if local_count == 1 else 's'}"
        load = machine.summary_text(self._machine_stats) if working else ''
        parts.append(f'{here} · {load}' if load else here)
        if self._local_problems:
            parts.append(f'{len(self._local_problems)} unreadable batch(es): {self._local_problems[0]}')
        if not self._farm_available:
            parts.append('Farm: no Deadline Client on this machine')
        elif self._farm_error:
            parts.append(f'Farm: {self._farm_error}')
        elif self._farm_updated:
            parts.append(f'Farm: updated {self._farm_updated} · {len(self._farm_rows)} jobs on the farm')
        else:
            parts.append('Farm: loading…')
        self._status.setText('   |   '.join(parts))

    # ── the job tree ──────────────────────────────────────

    def _visible_rows(self, hide_finished: bool | None = None) -> list[rows.JobRow]:
        """The rows the filters let through; ``hide_finished`` overrides its checkbox."""
        source = self._source.currentData()
        if hide_finished is None:
            hide_finished = self._hide_finished.isChecked()
        filters = dict(
            source=source,
            user=self._user if self._mine.isChecked() else None,
            project=self._project if self._this_project.isChecked() else None,
            hide_finished=hide_finished,
            text=self._search.text().strip(),
        )
        candidates = self._local_rows + self._farm_rows
        return [row for row in candidates if rows.keep(row, **filters)]

    def _on_filters_changed(self, *_args) -> None:
        if self._closed:
            return
        self._update_filters_button()
        self._sync_jobs()
        if self._source.currentData() != rows.LOCAL and not self._farm_rows:
            self._refresh_farm()

    def _sync_jobs(self) -> None:
        """Update the tree in place: selection, expansion and scroll survive a refresh."""
        visible = self._visible_rows()
        self._rows_by_id = {row.id: row for row in self._local_rows + self._farm_rows}
        batches: dict[str, list[rows.JobRow]] = {}
        for row in visible:
            batches.setdefault(row.batch_key, []).append(row)
        # Newest batch first.
        order = sorted(batches, key=lambda k: max(r.submitted for r in batches[k]), reverse=True)

        tree = self._jobs
        tree.setUpdatesEnabled(False)
        try:
            for key in [k for k in self._batch_items if k not in batches]:
                item = self._batch_items.pop(key)
                for i in range(item.childCount()):
                    self._job_items.pop(item.child(i).data(NAME, KEY_ROLE), None)
                tree.takeTopLevelItem(tree.indexOfTopLevelItem(item))
            for position, key in enumerate(order):
                jobs = batches[key]
                item = self._batch_items.get(key)
                if item is None:
                    item = QTreeWidgetItem()
                    item.setData(NAME, KEY_ROLE, key)
                    self._batch_items[key] = item
                    tree.insertTopLevelItem(position, item)
                    item.setExpanded(len(jobs) <= 12)
                elif tree.indexOfTopLevelItem(item) != position:
                    expanded = item.isExpanded()
                    selected = item.isSelected()
                    tree.takeTopLevelItem(tree.indexOfTopLevelItem(item))
                    tree.insertTopLevelItem(position, item)
                    item.setExpanded(expanded)
                    item.setSelected(selected)
                batch_submitted = self._fill_batch_item(item, jobs)
                wanted = {row.id for row in jobs}
                for i in reversed(range(item.childCount())):
                    child = item.child(i)
                    if child.data(NAME, KEY_ROLE) not in wanted:
                        self._job_items.pop(child.data(NAME, KEY_ROLE), None)
                        item.removeChild(child)
                for row in jobs:
                    child = self._job_items.get(row.id)
                    if child is None:
                        child = QTreeWidgetItem(item)
                        child.setData(NAME, KEY_ROLE, row.id)
                        self._job_items[row.id] = child
                    self._fill_job_item(child, row, batch_submitted)
        finally:
            tree.setUpdatesEnabled(True)
        job = self._current_job
        if job is not None and job.id in self._rows_by_id:
            self._current_job = self._rows_by_id[job.id]
        self._update_actions()
        pending = self._pending_select
        if pending is not None and pending in self._job_items:
            self._pending_select = None
            self._select_now(pending)

    def _fill_job_item(self, item: QTreeWidgetItem, row: rows.JobRow, batch_submitted: str) -> None:
        """A job under its batch row: where and who are the batch's, so its
        cells stay empty; Submitted shows only when it differs."""
        self._fill_state(item, row.status, row.progress, f'{row.done}/{row.total}', row.errors)
        item.setText(NAME, row.name)
        item.setToolTip(NAME, f'{row.name}\n{row.id}')
        submitted = _when(row.submitted)
        item.setText(SUBMITTED, '' if submitted == batch_submitted else submitted)
        item.setToolTip(SUBMITTED, row.submitted)
        self._fill_priority(item, [row])
        if row.preview_ready:
            item.setToolTip(
                NAME, f'{row.name}\n{row.id}\nPreview frames ready: '
                f'{row.preview_summary}\n{row.preview_folder}'
            )
        self._paint_highlight(item, row.id in self._highlighted)

    def _fill_batch_item(self, item: QTreeWidgetItem, jobs: list[rows.JobRow]) -> str:
        """The batch row; returns its Submitted text for its jobs to compare with."""
        statuses = [row.status for row in jobs]
        status = rows.batch_status(statuses)
        done = sum(row.done for row in jobs)
        total = sum(row.total for row in jobs)
        progress = sum(row.progress * row.total for row in jobs) / total if total else 0.0
        errors = sum(row.errors for row in jobs)
        self._fill_state(item, status, progress, f'{done}/{total}', errors)
        item.setText(STATUS, rows.batch_status_text(statuses))
        item.setToolTip(STATUS, rows.batch_status_text(statuses))
        bold = item.font(NAME)
        bold.setBold(True)
        item.setFont(NAME, bold)
        item.setText(NAME, rows.batch_title(jobs[0].batch, jobs[0].user))
        item.setToolTip(NAME, jobs[0].batch)
        item.setText(WHERE_COL, WHERE[jobs[0].source])
        item.setText(USER, jobs[0].user)
        first_submitted = min(row.submitted for row in jobs)
        submitted = _when(first_submitted)
        item.setText(SUBMITTED, submitted)
        item.setToolTip(SUBMITTED, first_submitted)
        self._fill_priority(item, jobs)
        return submitted

    def _fill_priority(self, item: QTreeWidgetItem, jobs: list[rows.JobRow]) -> None:
        """The Priority cell: the job's, or a batch's jobs' (``40–60`` when
        they differ); editable on a farm row only."""
        values = [row.priority for row in jobs]
        item.setText(PRIORITY, priority.text(values))
        item.setData(PRIORITY, PRIORITY_ROLE, priority.start_value(values))
        item.setTextAlignment(PRIORITY, Qt.AlignCenter)
        farm = bool(priority.farm_job_ids(jobs))
        # Set only on a change: a refresh rewriting the cell would reset an
        # open editor (Qt hands a changed cell's data to its editor).
        flags = item.flags()
        wanted = flags | Qt.ItemIsEditable if farm else flags & ~Qt.ItemIsEditable
        if wanted != flags:
            item.setFlags(wanted)
        item.setForeground(PRIORITY, QColor(TEXT_PRIMARY if farm else TEXT_DIM))
        item.setToolTip(PRIORITY, priority.TOOLTIP + '\nDouble-click to change it.' if farm else
                        "This machine runs its queue in order: priority is the farm's.")

    def _fill_state(self, item: QTreeWidgetItem, status: str, progress: float,
                    tasks: str, errors: int) -> None:
        """The cells a job and a batch row share. A finished row's text is
        dimmed, so the eye lands on the failed and live ones."""
        finished = _is_finished(status)
        text = QColor(TEXT_SECONDARY if finished else TEXT_PRIMARY)
        for column in (NAME, WHERE_COL, TASKS, USER, SUBMITTED):
            item.setForeground(column, text)
        # The state at a glance where the eye reads the row, the name: its
        # dot (see the legend), and a failed row's name in red.
        item.setIcon(NAME, status_dot(status))
        if status == queue.FAILED:
            item.setForeground(NAME, QColor(DANGER))
        colour = QColor(status_colour(status))
        item.setText(STATUS, status)
        item.setToolTip(STATUS, status)
        item.setForeground(STATUS, colour)
        item.setText(PROGRESS, f'{progress:.0f}%')
        item.setData(PROGRESS, PROGRESS_ROLE, progress)
        item.setData(PROGRESS, FINISHED_ROLE, finished)
        item.setForeground(PROGRESS, colour)
        item.setText(TASKS, tasks)
        item.setToolTip(TASKS, f'{tasks} tasks done')
        item.setText(ERRORS, str(errors) if errors else '')
        item.setForeground(ERRORS, QColor(WARNING))

    def _selected_rows(self) -> list[rows.JobRow]:
        """The selected jobs; a selected batch stands for all of its shown jobs."""
        found: dict[str, rows.JobRow] = {}
        for item in self._jobs.selectedItems():
            key = item.data(NAME, KEY_ROLE)
            if key in self._batch_items and item.parent() is None:
                for i in range(item.childCount()):
                    row = self._rows_by_id.get(item.child(i).data(NAME, KEY_ROLE))
                    if row is not None:
                        found[row.id] = row
            elif key in self._rows_by_id:
                found[key] = self._rows_by_id[key]
        return list(found.values())

    def _on_job_selection(self) -> None:
        items = self._jobs.selectedItems()
        job = None
        if items:
            item = items[0]
            key = item.data(NAME, KEY_ROLE)
            if item.parent() is None and item.childCount():
                key = item.child(0).data(NAME, KEY_ROLE)
            job = self._rows_by_id.get(key)
        if job is not None and job.id in self._highlighted:
            # Looked at: the tint has done its work.
            self._unhighlight(job.id)
        changed = (job is None) != (self._current_job is None) or (
            job is not None and self._current_job is not None and job.id != self._current_job.id
        )
        self._current_job = job
        if changed:
            self._task_tree.clear()
            self._task_items.clear()
            self._tasks = []
            self._clear_log()
            if job is None:
                self._tasks_label.setText(_NO_JOB)
            else:
                self._tasks_label.setText(f'Tasks of {job.name}')
                if job.source == rows.LOCAL:
                    self._load_local_tasks(job)
                else:
                    self._load_farm_tasks(job.id)
                self._load_context(job)
            self._refresh_machine()
        self._update_details()
        self._update_actions()

    def _load_context(self, job: rows.JobRow) -> None:
        """Read the job's context.json (what it renders, and how) off the GUI thread, once."""
        if job.id in self._contexts or job.id in self._contexts_loading:
            return
        if not job.arguments:
            self._contexts[job.id] = {}
            return
        self._contexts_loading.add(job.id)
        self._submit(
            rows.read_job_context, job.data_dir, job.arguments,
            on_done=lambda context: self._job_context_read(job.id, context),
            on_failed=lambda error: self._job_context_failed(job.id, error),
        )

    # ── tasks ─────────────────────────────────────────────

    def _load_local_tasks(self, job: rows.JobRow) -> None:
        try:
            tasks = rows.local_task_rows(Path(job.folder), job.job_index)
        except Exception as error:
            self._tasks_label.setText(f'Tasks of {job.name}: {error}')
            return
        self._show_tasks(tasks)

    def _show_tasks(self, tasks: list[rows.TaskRow]) -> None:
        from datetime import datetime
        now = datetime.now()
        self._tasks = tasks
        job = self._current_job
        job_status = job.status if job is not None else ''
        if job is not None and job_status != queue.FAILED:
            # Requeued: a reason read before would be stale when it fails again.
            self._job_failures.pop(job.id, None)
        if (
            job is not None and job.source != rows.LOCAL
            and job.id not in self._job_failures
            and any(rows.failed_with_job(t, job_status) for t in tasks)
        ):
            self._job_failures[job.id] = None
            self._submit(
                sources.errors_of, job,
                on_done=lambda errors: self._job_failure_read(job.id, errors),
                on_failed=lambda error: self._job_failure_unreadable(job.id, error),
            )
        tree = self._task_tree
        wanted = {task.index for task in tasks}
        for index in [i for i in self._task_items if i not in wanted]:
            item = self._task_items.pop(index)
            tree.takeTopLevelItem(tree.indexOfTopLevelItem(item))
        for task in tasks:
            item = self._task_items.get(task.index)
            if item is None:
                item = QTreeWidgetItem(tree)
                item.setData(T_TASK, KEY_ROLE, task.index)
                self._task_items[task.index] = item
            colour = QColor(status_colour(task.status))
            item.setText(T_TASK, str(task.index))
            item.setIcon(T_TASK, status_dot(task.status))
            item.setText(T_FRAMES, task.frames)
            item.setText(T_STATUS, task.status)
            item.setForeground(T_STATUS, colour)
            item.setText(T_PROGRESS, f'{task.progress}%')
            item.setData(T_PROGRESS, PROGRESS_ROLE, task.progress)
            item.setData(T_PROGRESS, FINISHED_ROLE, _is_finished(task.status))
            item.setForeground(T_PROGRESS, colour)
            text = QColor(TEXT_SECONDARY if _is_finished(task.status) else TEXT_PRIMARY)
            for column in (T_TASK, T_FRAMES, T_WORKER, T_STARTED, T_FINISHED):
                item.setForeground(column, text)
            if task.status == queue.FAILED:
                item.setForeground(T_TASK, QColor(DANGER))
            item.setText(T_WORKER, task.worker)
            item.setText(T_STARTED, _when(task.started))
            item.setText(T_FINISHED, _when(task.finished))
            # The render time: how long it took, or, while it renders, how
            # long it has been at it (in the rendering blue).
            seconds = rows.task_seconds(task, now)
            took = rows.duration_text(seconds)
            rendering = task.status == queue.RENDERING
            item.setText(T_TIME, took)
            item.setForeground(T_TIME, QColor(STATUS_COLOURS[queue.RENDERING]) if rendering else text)
            item.setToolTip(T_TIME, (f'Rendering for {took}' if rendering else f'Rendered in {took}') if took else '')
            error = task.error or (f'{task.errors} error report(s)' if task.errors else '')
            if not error and job is not None and rows.failed_with_job(task, job_status):
                error = self._job_failures.get(job.id) or "failed with its job (reading its job's errors…)"
            item.setText(T_ERROR, error.splitlines()[0] if error else '')
            item.setToolTip(T_ERROR, error)
            # Red for the task that failed, amber for errors a task got past.
            item.setForeground(T_ERROR, QColor(DANGER if task.status == queue.FAILED else WARNING))
        if not tree.selectedItems() and tasks:
            # Open on the task worth reading: the one rendering, else the
            # last that failed, else the last that ran.
            pick = next((t for t in tasks if t.status == queue.RENDERING), None)
            pick = pick or next((t for t in reversed(tasks) if t.status == queue.FAILED), None)
            pick = pick or next((t for t in reversed(tasks) if t.started), None)
            if pick is not None:
                self._task_items[pick.index].setSelected(True)
        self._update_details()

    def _selected_task(self) -> rows.TaskRow | None:
        items = self._task_tree.selectedItems()
        if not items:
            return None
        index = items[0].data(T_TASK, KEY_ROLE)
        return next((t for t in self._tasks if t.index == index), None)

    def _selected_tasks(self) -> list[rows.TaskRow]:
        """Every selected task, in the list's order."""
        picked = {item.data(T_TASK, KEY_ROLE) for item in self._task_tree.selectedItems()}
        return [task for task in self._tasks if task.index in picked]

    def _on_task_selection(self) -> None:
        self._show_task_log()
        self._update_actions()

    def _show_task_log(self) -> None:
        job, task = self._current_job, self._selected_task()
        if job is None or task is None:
            self._clear_log()
            return
        if job.source == rows.LOCAL:
            key = ('local', task.log_path)
            if key != self._log_key:
                self._clear_log()
                self._log_key = key
                self._log_label.setText(f'Log of task {task.index} ({task.frames})')
                self._follow_local_log()
        else:
            key = ('farm', job.id, task.frames)
            if key != self._log_key:
                self._clear_log()
                self._log_key = key
                self._log_label.setText(f'Reports of task {task.index} ({task.frames})')
                self._set_log_text('Reading the task\'s reports from Deadline…', follow=False)
                self._submit(
                    deadline_jobs.task_reports, job.id, task.frames,
                    on_done=lambda reports: self._farm_reports_read(key, reports),
                    on_failed=self._deadline_read_failed,
                )

    # ── the log ───────────────────────────────────────────

    def _clear_log(self) -> None:
        self._log_key = None
        self._log_offset = 0
        self._log.clear()
        self._reports = []
        self._report_combo.blockSignals(True)
        self._report_combo.clear()
        self._report_combo.blockSignals(False)
        self._report_combo.setVisible(False)
        self._log_label.setText('Log')

    def _set_log_text(self, text: str, follow: bool) -> None:
        self._log.setPlainText(text)
        if follow:
            self._log.verticalScrollBar().setValue(self._log.verticalScrollBar().maximum())

    def _follow_local_log(self) -> None:
        """Append what the local task's log gained since the last read."""
        if self._log_key is None or self._log_key[0] != 'local':
            return
        path = Path(self._log_key[1])
        try:
            with open(path, 'rb') as handle:
                handle.seek(self._log_offset)
                data = handle.read()
        except FileNotFoundError:
            if self._log_offset == 0 and not self._log.toPlainText():
                self._log.setPlainText('(this task has not run yet)')
            return
        if not data:
            return
        if self._log_offset == 0:
            self._log.clear()
        # Only whole lines: the rest is read with the next tick.
        cut = data.rfind(b'\n') + 1
        if cut == 0:
            return
        self._log_offset += cut
        scrollbar = self._log.verticalScrollBar()
        at_end = scrollbar.value() >= scrollbar.maximum() - 4
        self._log.appendPlainText(data[:cut].decode('utf-8', errors='replace').rstrip('\n'))
        if self._follow.isChecked() and at_end:
            scrollbar.setValue(scrollbar.maximum())

    def _show_reports(self, reports: list) -> None:
        self._reports = reports
        combo = self._report_combo
        combo.blockSignals(True)
        combo.clear()
        for report in reports:
            label = f"{'Error' if report.kind == 'error' else 'Log'} · {_when(report.created)}"
            if report.worker:
                label += f' · {report.worker}'
            if report.summary:
                label += f' · {report.summary[:80]}'
            combo.addItem(label, report.path)
        combo.blockSignals(False)
        combo.setVisible(bool(reports))
        if not reports:
            self._set_log_text(
                'Deadline has no reports for this task yet (a report is written '
                'when a task finishes or fails).', follow=False,
            )
            return
        combo.setCurrentIndex(0)
        self._on_report_chosen(0)

    def _on_report_chosen(self, index: int) -> None:
        path = self._report_combo.itemData(index)
        if not path:
            return
        self._set_log_text('Reading the report…', follow=False)
        self._submit(
            deadline_jobs.report_text, path,
            on_done=lambda text: self._report_text_read(path, text),
            on_failed=self._deadline_read_failed,
        )

    # ── details ───────────────────────────────────────────

    def _show_details_placeholder(self) -> None:
        self._details.clear()
        self._detail_items = []
        self._detail_layout = None
        item = QTreeWidgetItem(self._details, [_NO_DETAILS])
        item.setFirstColumnSpanned(True)
        item.setForeground(D_KEY, QColor(TEXT_DIM))
        item.setFlags(Qt.NoItemFlags)

    def _detail_sections(self) -> list[tuple[str, list[rows.Detail]]]:
        job = self._current_job
        names = {row.id: row.name for row in self._rows_by_id.values()}
        sections = rows.job_details(job, self._tasks, self._contexts.get(job.id), names)
        failure = self._job_failures.get(job.id)
        if failure and job.status == queue.FAILED:
            # Its own section, first: the reason a task shows no error (#46).
            sections.insert(0, ('Why it failed', [rows.Detail('Reason', failure)]))
        stats = self._machine_stats
        if job.source == rows.LOCAL and job.status == queue.RENDERING and stats is not None:
            load = [rows.Detail(key, value, tip) for key, value, tip in machine.stat_rows(stats)]
            if load:
                titles = [title for title, _details in sections]
                after = next((titles.index(t) + 1 for t in ('Renderer', 'Frames', 'Job') if t in titles), 0)
                sections.insert(after, (_MACHINE_SECTION, load))
        return sections

    def _update_details(self) -> None:
        """Fill the details pane; in place while its rows stay the same, so it does not flicker."""
        if self._current_job is None:
            if self._detail_layout is not None:
                self._show_details_placeholder()
            return
        sections = self._detail_sections()
        layout = [(title, [d.key for d in details]) for title, details in sections]
        tree = self._details
        if layout == self._detail_layout:
            flat = [d for _title, details in sections for d in details]
            for (item, _old), detail in zip(self._detail_items, flat):
                self._fill_detail(item, detail)
            self._detail_items = [(item, d) for (item, _old), d in zip(self._detail_items, flat)]
            return
        scroll = tree.verticalScrollBar().value()
        tree.setUpdatesEnabled(False)
        try:
            tree.clear()
            self._detail_items = []
            for title, details in sections:
                head = QTreeWidgetItem(tree, [title])
                head.setFirstColumnSpanned(True)
                font = head.font(D_KEY)
                font.setBold(True)
                head.setFont(D_KEY, font)
                head.setForeground(D_KEY, QColor(TEXT_SECONDARY))
                head.setFlags(Qt.ItemIsEnabled)
                for detail in details:
                    item = QTreeWidgetItem(tree)
                    item.setForeground(D_KEY, QColor(TEXT_SECONDARY))
                    self._fill_detail(item, detail)
                    self._detail_items.append((item, detail))
            self._detail_layout = layout
        finally:
            tree.setUpdatesEnabled(True)
        tree.verticalScrollBar().setValue(scroll)

    def _fill_detail(self, item: QTreeWidgetItem, detail: rows.Detail) -> None:
        item.setText(D_KEY, detail.key)
        item.setText(D_VALUE, detail.value)
        tip = detail.tip or detail.value
        item.setToolTip(D_VALUE, tip)
        item.setToolTip(D_KEY, tip)
        item.setData(D_VALUE, PATH_ROLE, detail.path)
        colour = TEXT_PRIMARY
        if detail.key == 'Status':
            colour = STATUS_COLOURS.get(detail.value, TEXT_PRIMARY)
        elif detail.path:
            colour = ACCENT
        item.setForeground(D_VALUE, QColor(colour))

    def _selected_detail(self) -> rows.Detail | None:
        items = self._details.selectedItems()
        if not items:
            return None
        return next((d for item, d in self._detail_items if item is items[0]), None)

    def _on_detail_double_clicked(self, item: QTreeWidgetItem, _column: int) -> None:
        path = item.data(D_VALUE, PATH_ROLE)
        if path:
            _open_folder_of(path)

    def _on_details_menu(self, position) -> None:
        detail = self._selected_detail()
        item = self._details.itemAt(position)
        if item is not None:
            detail = next((d for i, d in self._detail_items if i is item), detail)
        menu = QMenu(self)
        if detail is not None and detail.path:
            menu.addAction('Open folder', lambda: _open_folder_of(detail.path))
        copy = menu.addAction('Copy value', lambda: _copy(detail.tip if detail.path else detail.value))
        copy.setEnabled(detail is not None)
        menu.addAction('Copy all details', self._copy_details).setEnabled(bool(self._detail_items))
        menu.exec(self._details.viewport().mapToGlobal(position))

    def _copy_details(self) -> None:
        if self._current_job is None:
            return
        lines = []
        for title, details in self._detail_sections():
            lines.append(f'{title}:')
            lines.extend(f'  {d.key}: {d.path or d.value}' for d in details)
        _copy('\n'.join(lines))

    # ── context menus ─────────────────────────────────────

    def _add_job_actions(self, menu: QMenu, suffix: str = '') -> None:
        """The action buttons, enabled as they are."""
        groups = (('suspend', 'resume'), ('retry', 'requeue'), ('cancel', 'remove', 'delete'))
        for position, group in enumerate(groups):
            if position:
                menu.addSeparator()
            for command in group:
                button = self._action_buttons[command]
                action = menu.addAction(
                    ACTION_LABELS[command] + suffix,
                    lambda c=command: self._run_action(c),
                )
                action.setEnabled(button.isEnabled())
                action.setToolTip(button.toolTip())

    def _on_job_menu(self, position) -> None:
        selected = self._selected_rows()
        if not selected:
            return
        menu = QMenu(self)
        menu.setToolTipsVisible(True)
        self._add_job_actions(menu)
        menu.addSeparator()
        self._add_priority_menu(menu, selected)
        if len(selected) == 1 and selected[0].source == rows.FARM:
            from tumblepipe.farm.manager.run_here import RUNNABLE
            action = menu.addAction('Run on this machine…', lambda: self._run_here(selected[0]))
            action.setEnabled(selected[0].status in RUNNABLE)
            action.setToolTip(
                'Queue this job, and the jobs on the farm that wait on it, on '
                'this machine with the same job files: nothing is exported '
                'or rendered again.'
            )
        menu.addSeparator()
        menu.addAction('Open job folder', self._on_open_job_dir).setEnabled(self._open_job_dir.isEnabled())
        menu.addAction(self._open_output_action)
        self._add_preview_action(menu, selected)
        menu.addSeparator()
        self._add_workers_action(menu, selected)
        menu.addSeparator()
        menu.addAction('Copy job ID' if len(selected) == 1 else 'Copy job IDs',
                       lambda: _copy('\n'.join(row.id for row in selected)))
        menu.addAction('Copy name' if len(selected) == 1 else 'Copy names',
                       lambda: _copy('\n'.join(row.name for row in selected)))
        menu.exec(self._jobs.viewport().mapToGlobal(position))

    def _add_priority_menu(self, menu: QMenu, selected: list[rows.JobRow]) -> QMenu:
        """*Set priority* for the selected farm jobs: the project's presets,
        then *Other…* for any value."""
        farm = [row for row in selected if row.source == rows.FARM]
        current = priority.text(row.priority for row in farm)
        sub = menu.addMenu(f'{priority.LABEL} ({current})' if current else priority.LABEL)
        sub.setToolTipsVisible(True)
        sub.menuAction().setToolTip(priority.TOOLTIP if farm else 'Only farm jobs have a priority to set')
        sub.setEnabled(bool(farm))
        start = priority.start_value(row.priority for row in farm)
        for preset in self._presets:
            action = sub.addAction(preset.label, lambda v=preset.value: self._set_priority(farm, v))
            action.setCheckable(True)
            action.setChecked(bool(farm) and all(row.priority == preset.value for row in farm))
        if self._presets:
            sub.addSeparator()
        sub.addAction('Other…', lambda: self._ask_priority(farm, start))
        return sub

    def _ask_priority(self, farm: list[rows.JobRow], start: int) -> None:
        value, ok = QInputDialog.getInt(
            self, 'Farm Manager',
            f'Priority for {_jobs(len(farm))} on the farm '
            f'({priority.MIN_PRIORITY}–{priority.MAX_PRIORITY}, higher renders first):',
            start, priority.MIN_PRIORITY, priority.MAX_PRIORITY,
        )
        if ok:
            self._set_priority(farm, value)

    def _on_priority_edited(self, index, value: int) -> None:
        """The Priority cell was edited: its job, or its batch's shown jobs."""
        item = self._jobs.itemFromIndex(index)
        if item is None:
            return
        key = item.data(NAME, KEY_ROLE)
        if item.parent() is None and key in self._batch_items:
            keys = [item.child(i).data(NAME, KEY_ROLE) for i in range(item.childCount())]
        else:
            keys = [key]
        self._set_priority([self._rows_by_id[k] for k in keys if k in self._rows_by_id], value)

    def _set_priority(self, selected: list[rows.JobRow], value: int) -> None:
        """Set ``value`` on the farm jobs among ``selected`` not at it yet."""
        value = priority.clamp(value)
        if not priority.farm_job_ids(selected):
            self._say('Only farm jobs have a priority to set', error=True)
            return
        ids = priority.changed(selected, value)
        if not ids:
            self._say(f'Already at priority {value}')
            return
        self._say(f'Setting priority {value} on {_jobs(len(ids))}…')
        self._submit(
            deadline_jobs.set_priority, ids, value,
            on_done=lambda took: self._farm_priority_set(took, len(ids)),
            on_failed=lambda error: self._farm_priority_failed(value, error),
        )

    def _add_preview_action(self, menu: QMenu, selected: list[rows.JobRow]):
        """*Preview in Cinedex* (#85): the selected job's frames, or a batch's
        best (``frames_preview``), enabled when there are frames to show or,
        for a job still rendering, frames to wait for, and otherwise saying
        why."""
        target = frames_preview.best_target(selected)
        action = menu.addAction(frames_preview.LABEL, lambda: self._preview_in_cinedex(target))
        action.setEnabled(target.enabled)
        if target.waiting:
            action.setToolTip(
                f'Open {target.row.name} in Cinedex: no frame is rendered yet, '
                f'they show as they land\n{target.folder}'
            )
        elif target.enabled:
            what = 'movie' if frames_preview.is_movie_file(target.folder) else 'frames'
            action.setToolTip(f'Show the {what} of {target.row.name} in Cinedex\n{target.folder}')
        else:
            action.setToolTip(target.reason)
        return action

    def _preview_in_cinedex(self, target: frames_preview.Target) -> None:
        """Open ``target``'s frames in Cinedex (``cinedex --frames``), at
        the shot's fps with the job's frames not rendered yet as gaps
        (``frames_preview.launch_options``); a missing player or ``$OCIO``
        is said in a message box."""
        if not target.enabled:
            return
        try:
            from tumblepipe.pipe import review_playlist
            fps, expect = frames_preview.launch_options(target.row)
            review_playlist.open_preview_frames(target.folder, fps, expect)
        except Exception as error:
            log.warning('Cannot preview %s in Cinedex', target.folder, exc_info=True)
            QMessageBox.warning(
                self, 'Farm Manager',
                f'Cannot show the frames in Cinedex:\n\n{error}\n\n{target.folder}',
            )

    def _on_task_menu(self, position) -> None:
        task = self._selected_task()
        if task is None or self._current_job is None:
            return
        menu = QMenu(self)
        # The job's output folder, as Deadline's task menu has it (#146).
        menu.addAction(self._open_output_action)
        menu.addAction('Open log folder', self._on_open_log).setEnabled(self._open_log.isEnabled())
        menu.addAction('Copy log', lambda: _copy(self._log.toPlainText())).setEnabled(
            bool(self._log.toPlainText())
        )
        menu.addAction('Copy frames', lambda: _copy(task.frames))
        if task.error:
            menu.addAction('Copy error', lambda: _copy(task.error))
        menu.addSeparator()
        # Render again (#92): these tasks into the same version, and the
        # jobs that follow them
        job = self._current_job
        tasks = self._selected_tasks()
        label = render_again.LABEL + (f' ({len(tasks)} tasks)…' if len(tasks) > 1 else '…')
        again = menu.addAction(label, lambda: self._render_again(job, tasks))
        again.setEnabled(bool(tasks) and job.source in (rows.LOCAL, rows.FARM))
        again.setToolTip(render_again.TOOLTIP)
        menu.setToolTipsVisible(True)
        menu.addSeparator()
        # Suspend, retry and cancel work on the whole job, on Deadline's
        # job menu as here.
        self._add_job_actions(menu, ' job')
        menu.exec(self._task_tree.viewport().mapToGlobal(position))

    # ── actions ───────────────────────────────────────────

    def _update_actions(self) -> None:
        selected = self._selected_rows()
        sources = {row.source for row in selected}
        for command, button in self._action_buttons.items():
            button.setEnabled(any(command in rows.ACTIONS[s] for s in sources))
        self._open_job_dir.setEnabled(any(row.job_dir for row in selected))
        has_output = any(row.outputs for row in selected)
        self._open_output.setEnabled(has_output)
        self._open_output_action.setEnabled(has_output)
        task = self._selected_task()
        self._open_log.setEnabled(bool(task and task.log_path and Path(task.log_path).exists()))
        self._follow.setVisible(self._log_key is not None and self._log_key[0] == 'local')

    def _run_action(self, command: str) -> None:
        selected = self._selected_rows()
        local = [row for row in selected if row.source == rows.LOCAL and command in rows.ACTIONS[rows.LOCAL]]
        farm = [row for row in selected if row.source == rows.FARM and command in rows.ACTIONS[rows.FARM]]
        if command == 'delete' and farm:
            names = '\n'.join(_first_lines([f'  {row.name}' for row in farm]))
            if QMessageBox.question(
                self, 'Farm Manager',
                f'Delete {len(farm)} job(s) from the Deadline farm?\n\n{names}',
            ) != QMessageBox.Yes:
                return
        if command == 'remove' and local:
            folders = sorted({row.folder for row in local})
            if QMessageBox.question(
                self, 'Farm Manager',
                f'Take {len(folders)} batch(es) off this machine\'s list? Anything '
                'still rendering in them is cancelled; their outputs stay.',
            ) != QMessageBox.Yes:
                return
        if local:
            try:
                self._local_action(command, local)
            except Exception as error:
                QMessageBox.warning(self, 'Farm Manager', f'{ACTION_LABELS[command]} failed:\n\n{error}')
        if farm:
            self._farm_control(command, [row.id for row in farm])

    def _run_here(self, row: rows.JobRow) -> None:
        """Run on this machine (#50): plan off the GUI thread, then ask."""
        self._say(f'Reading the farm for {row.name}…')
        self._submit(_plan_run_here, row.id, on_done=self._confirm_run_here, on_failed=self._run_here_failed)

    def _confirm_run_here(self, the_plan) -> None:
        from tumblepipe.farm.manager import run_here
        names = '\n'.join(_first_lines([f'  {name}' for name in the_plan.names]))
        box = QMessageBox(self)
        box.setWindowTitle('Farm Manager')
        box.setIcon(QMessageBox.Question)
        box.setText(
            f'Run {_jobs(len(the_plan.names))} on this machine, with the job files '
            f'already written?\n\n{names}'
        )
        box.setInformativeText(
            'The farm copies can be suspended, so nothing on the farm waits on '
            'them or runs them twice (Resume brings them back).'
        )
        suspend = box.addButton('Run here, suspend the farm copies', QMessageBox.AcceptRole)
        keep = box.addButton('Run here, leave the farm copies', QMessageBox.AcceptRole)
        box.addButton(QMessageBox.Cancel)
        box.setDefaultButton(suspend)
        box.exec()
        clicked = box.clickedButton()
        if clicked not in (suspend, keep):
            return
        import platform
        from tumblepipe.api import get_user_name
        try:
            document = run_here.batch_document(the_plan, get_user_name(), platform.node())
            queue.add_batch(self._root, document)
            runner.ensure_running(self._root)
        except Exception as error:
            QMessageBox.warning(self, 'Farm Manager', f'Could not queue it on this machine:\n\n{error}')
            return
        self._say(f'{_jobs(len(the_plan.names))} queued on this machine')
        self._refresh_local()
        if clicked is suspend:
            self._farm_control('suspend', the_plan.ids)

    def _render_again(self, job: rows.JobRow, tasks: list[rows.TaskRow]) -> None:
        """Plan Render again off the GUI thread (it reads the batch's tasks
        and contexts); the plan comes back to :meth:`_confirm_render_again`."""
        if job is None or not tasks:
            return
        self._say(f'{render_again.LABEL}: reading what follows {job.name}…')
        self._submit(
            _plan_render_again, job, list(tasks), list(self._local_rows) + list(self._farm_rows),
            on_done=self._confirm_render_again,
            on_failed=lambda error: self._render_again_failed(error, started=False),
        )

    def _confirm_render_again(self, the_plan: render_again.Plan) -> None:
        names = '\n'.join(_first_lines([
            f'  {part.row.name}: {len(part.tasks)} task{"s" if len(part.tasks) != 1 else ""}'
            for part in the_plan.parts
        ]))
        box = QMessageBox(self)
        box.setWindowTitle('Farm Manager')
        box.setIcon(QMessageBox.Question)
        box.setText(f'{render_again.LABEL}: {render_again.summary(the_plan)}?\n\n{names}')
        box.setInformativeText(
            f'{the_plan.receipt_count} receipt{"s" if the_plan.receipt_count != 1 else ""} '
            'are deleted first, so the workers render those frames again into the '
            'same version. The jobs after the first wait for it again.'
        )
        go = box.addButton(render_again.LABEL, QMessageBox.AcceptRole)
        box.addButton(QMessageBox.Cancel)
        box.setDefaultButton(go)
        box.exec()
        if box.clickedButton() is not go:
            return
        self._submit(
            _carry_out_render_again, the_plan,
            on_done=lambda local: self._render_again_done(the_plan.task_count, local),
            on_failed=lambda error: self._render_again_failed(error, started=True),
        )

    def _local_action(self, command: str, selected: list[rows.JobRow]) -> None:
        if command == queue.REMOVE:
            for folder in sorted({row.folder for row in selected}):
                queue.request(Path(folder), queue.REMOVE)
        else:
            for row in selected:
                queue.request(Path(row.folder), command, row.job_index)
        # The runner applies requests; start it if it stopped (a resume or
        # retry is work for it again).
        runner.ensure_running(self._root)
        self._say(f'{ACTION_LABELS[command]} requested on this machine for {_jobs(len(selected))}')

    # ── clean-ups ─────────────────────────────────────────

    def _cleanup_candidates(self, kind: str) -> list[cleanup.Removal]:
        """The batches the clean-up ``kind`` removes now: of those the filters
        let through (source, Only mine, Only this project, the search),
        finished ones included while *Hide finished* hides them, each judged
        whole against every job read."""
        return cleanup.removable(
            self._local_rows + self._farm_rows, self._visible_rows(hide_finished=False), kind,
        )

    def _update_cleanup_menu(self) -> None:
        """Count each clean-up's batches as the menu opens; one with none is greyed."""
        for kind, label, _tip in CLEANUP_ITEMS:
            count = len(self._cleanup_candidates(kind))
            action = self._cleanup_actions[kind]
            action.setText(f'{label} ({_batches(count)})' if count else label)
            action.setEnabled(bool(count))

    def _clean_up(self, kind: str) -> None:
        """Remove the batches of a clean-up, once confirmed.

        What is removed is what was confirmed and still qualifies on a
        fresh read (``cleanup.recheck``): a batch retried while the
        question was open is left alone.
        """
        chosen = self._cleanup_candidates(kind)
        if not chosen:
            self._say(f'Nothing {CLEANUP_WORDS[kind]} to clean up')
            return
        if not self._confirm_cleanup(kind, chosen):
            return
        local = [removal for removal in chosen if removal.source == rows.LOCAL]
        farm = [removal for removal in chosen if removal.source == rows.FARM]
        if local:
            try:
                again = cleanup.recheck(rows.local_rows(self._root)[0], local, kind)
                count = cleanup.remove_local(again, self._root, start=runner.ensure_running)
            except Exception as error:
                self._say('Clean-up failed on this machine', error=True)
                QMessageBox.warning(self, 'Farm Manager', f'Clean-up failed:\n\n{error}')
            else:
                text = f"Clean-up: {_batches(count)} taken off this machine's list"
                if len(local) > count:
                    text += f'; {len(local) - count} left, no longer finished'
                self._say(text)
                self._refresh_local()
        if farm:
            self._submit(_farm_cleanup, farm, kind, on_done=self._farm_cleanup_done,
                         on_failed=self._farm_cleanup_failed)

    def _confirm_cleanup(self, kind: str, chosen: list[cleanup.Removal]) -> bool:
        """Ask before a clean-up, naming its batches, the farm's and this machine's apart."""
        farm = [removal for removal in chosen if removal.source == rows.FARM]
        local = [removal for removal in chosen if removal.source == rows.LOCAL]
        count = len(chosen)
        jobs = sum(len(removal.jobs) for removal in chosen)
        lines = [
            f"Remove {count} {CLEANUP_WORDS[kind]} batch{'' if count == 1 else 'es'} "
            f'({_jobs(jobs)})?'
        ]
        if farm:
            lines += ['', 'Deleted from the Deadline farm:', *_removal_lines(farm)]
        if local:
            lines += ['', "Taken off this machine's list:", *_removal_lines(local)]
        if kind == cleanup.SUPERSEDED:
            lines += ['', 'The newest run of each stays.']
        lines += ['', 'Their outputs stay.']
        return QMessageBox.question(self, 'Farm Manager', '\n'.join(lines)) == QMessageBox.Yes

    def _say(self, text: str, error: bool = False) -> None:
        """Answer an action in the footer, with the time it was answered."""
        from datetime import datetime
        self._message.setStyleSheet(_ERROR_MESSAGE_STYLE if error else _MESSAGE_STYLE)
        self._message.setText(f"{text} at {datetime.now().strftime('%H:%M:%S')}")

    def _on_open_job_dir(self) -> None:
        for row in self._selected_rows():
            if row.job_dir:
                desktop.open_in_file_browser(Path(row.job_dir))
                return

    def _on_open_output(self) -> None:
        for row in self._selected_rows():
            if row.outputs:
                _open_folder_of(row.outputs[0])
                return

    def _on_open_log(self) -> None:
        task = self._selected_task()
        if task and task.log_path:
            desktop.open_in_file_browser(Path(task.log_path).parent)

    # ── panels and filters (#145) ────────────────────────

    def _on_panel_toggled(self, panel: str, shown: bool) -> None:
        self._show_panel(panel, shown)
        self._remember(panel=panel, shown=shown)
        if panel == panel_layout.WORKERS and shown:
            self._refresh_workers()

    def _show_panel(self, panel: str, shown: bool) -> None:
        """Show or hide a panel; the tasks-and-log row goes when both are hidden."""
        self._panels[panel].setVisible(shown)
        button = self._panel_buttons[panel]
        if button.isChecked() != shown:
            button.setChecked(shown)
        self._bottom_splitter.setVisible(
            self.panel_shown(panel_layout.TASKS) or self.panel_shown(panel_layout.LOG)
        )

    def panel_shown(self, panel: str) -> bool:
        return self._panel_buttons[panel].isChecked()

    def _on_filters_toggled(self, opened: bool) -> None:
        self._filter_row.setVisible(opened)
        self._remember(opened=opened)

    def _remember(self, **changes) -> None:
        """Keep a layout change in the artist's prefs (``layout.remember``)."""
        self._remembered = panel_layout.remember(self._remembered, **changes)
        try:
            from tumblepipe.asset_browser.prefs import update_prefs
            update_prefs(farm_manager=self._remembered)
        except Exception:
            log.warning('Farm Manager: could not save its layout', exc_info=True)

    def _current_filters(self) -> panel_layout.Filters:
        return panel_layout.Filters(
            source=self._source.currentData(),
            mine=self._mine.isChecked(),
            this_project=self._this_project.isChecked(),
            hide_finished=self._hide_finished.isChecked(),
        )

    def filters_changed(self) -> list[str]:
        """The folding filters away from their defaults, worded."""
        return panel_layout.changed_filters(self._current_filters(), self._default_filters, self._project)

    def _update_filters_button(self) -> None:
        """The Filters button counts the filters away from their defaults,
        in the accent colour, so folded ones that hide jobs are seen."""
        changed = self.filters_changed()
        self._filters_button.setText(panel_layout.filters_button_text(changed))
        self._filters_button.setToolTip(panel_layout.filters_tip(changed))
        self._filters_button.setStyleSheet(_CHANGED_FILTERS_STYLE if changed else '')
        self._reset_filters.setEnabled(bool(changed))

    def _on_reset_filters(self) -> None:
        default = self._default_filters
        self._mine.setChecked(default.mine)
        self._this_project.setChecked(default.this_project)
        self._hide_finished.setChecked(default.hide_finished)
        self._source.setCurrentIndex(max(0, self._source.findData(default.source)))

    # ── workers (#144) ────────────────────────────────────

    def _refresh_workers(self) -> None:
        """Read the farm's workers off the GUI thread, while the panel shows."""
        if self._workers_loading or self._closed or not self.panel_shown(panel_layout.WORKERS):
            return
        if not self._farm_available:
            self._workers_panel.set_note(
                "Workers: no Deadline Client on this machine, so the farm's workers cannot be read"
            )
            return
        self._workers_loading = True
        if self._worker_rows is None:
            self._workers_panel.set_note('Workers: reading the farm…')
        self._submit(deadline_jobs.fetch_workers, on_done=self._workers_read, on_failed=self._workers_failed)

    def _workers_read(self, found: list[workers.WorkerRow]) -> None:
        self._workers_loading = False
        self._worker_rows = list(found)
        self._workers_panel.set_rows(self._worker_rows)

    def _workers_failed(self, error: Exception) -> None:
        from tumblepipe.apps.deadline import DeadlineNotInstalled
        self._workers_loading = False
        if isinstance(error, DeadlineNotInstalled):
            self._farm_available = False
        self._workers_panel.set_note(f'Workers: could not read the farm: {error}')
        log.warning('Farm Manager: reading the workers failed', exc_info=error)

    def _add_workers_action(self, menu: QMenu, selected: list[rows.JobRow]) -> None:
        """Workers…: which workers may take the selected farm jobs. Greyed,
        with why, for this machine's jobs and without a Deadline Client."""
        farm = [row for row in selected if row.source == rows.FARM]
        action = menu.addAction('Workers…', lambda: self._edit_worker_lists(farm))
        if not farm:
            action.setEnabled(False)
            action.setToolTip(workers.LOCAL_TIP)
        elif not self._farm_available:
            action.setEnabled(False)
            action.setToolTip('No Deadline Client on this machine')
        else:
            local = len(selected) - len(farm)
            action.setToolTip(
                "Choose the workers that may take the selected farm jobs (Deadline's job "
                'worker list)' + (f"; this machine's {_jobs(local)} are left out" if local else '')
            )

    def _edit_worker_lists(self, farm: list[rows.JobRow]) -> None:
        if not farm:
            return
        if self._worker_rows is None:
            # The dialog lists every worker: read them first.
            self._say("Reading the farm's workers")
            self._submit(
                deadline_jobs.fetch_workers,
                on_done=lambda found: self._workers_read_for_dialog(found, farm),
                on_failed=self._workers_failed_for_dialog,
            )
            return
        self._ask_worker_lists(farm)

    def _workers_read_for_dialog(self, found: list[workers.WorkerRow], farm: list[rows.JobRow]) -> None:
        self._workers_read(found)
        self._ask_worker_lists(farm)

    def _workers_failed_for_dialog(self, error: Exception) -> None:
        self._workers_failed(error)
        QMessageBox.warning(self, 'Farm Manager', f"Could not read the farm's workers:\n\n{error}")

    def worker_names(self, farm: list[rows.JobRow]) -> list[str]:
        """The dialog's workers: the farm's, then any a job lists that the farm no longer has."""
        names = [row.name for row in self._worker_rows or ()]
        known = {name.casefold() for name in names}
        for row in farm:
            for name in row.worker_list.workers:
                if name.casefold() not in known:
                    known.add(name.casefold())
                    names.append(name)
        return names

    def _ask_worker_lists(self, farm: list[rows.JobRow]) -> None:
        dialog = WorkerListDialog([(row.name, row.worker_list) for row in farm], self.worker_names(farm), self)
        if dialog.exec() != WorkerListDialog.Accepted:
            return
        deny, allow = dialog.changes()
        if deny or allow:
            self._apply_worker_lists([row.id for row in farm], deny, allow)

    def _apply_worker_lists(self, job_ids: list[str], deny: list[str], allow: list[str]) -> None:
        """Plan against a fresh read of the jobs and send, off the GUI thread."""
        self._submit(
            _set_worker_lists, job_ids, deny, allow,
            on_done=self._worker_lists_set, on_failed=self._worker_lists_failed,
        )

    def _worker_lists_set(self, result: tuple[int, int]) -> None:
        changed, blocked = result
        text = f'Workers changed for {_jobs(changed)}'
        if blocked:
            them = 'it' if blocked == 1 else 'them'
            text += f'; {_jobs(blocked)} left unchanged: no worker would be left to take {them}'
        self._say(text, error=bool(blocked))
        self._refresh_farm()

    def _worker_lists_failed(self, error: Exception) -> None:
        QMessageBox.warning(self, 'Farm Manager', f'Changing the workers failed:\n\n{error}')
        self._refresh_farm()

    # ── lifetime ──────────────────────────────────────────

    def set_source(self, source: str | None) -> None:
        self._source.setCurrentIndex(max(0, self._source.findData(source)))

    def closeEvent(self, event) -> None:
        for timer in (self._local_timer, self._farm_timer, self._futures_timer, self._machine_timer,
                      self._workers_timer):
            timer.stop()
        self._closed = True
        self._executor.shutdown(wait=False, cancel_futures=True)
        super().closeEvent(event)
        if event.isAccepted():
            # WA_DeleteOnClose: drop what PySide keeps on the job trees before
            # Qt deletes them in creation order (qt_lifetime).
            from tumblepipe.util.qt_lifetime import release_kept_references
            release_kept_references(self)


# ── worker-thread calls (no Qt in here) ───────────────────

def _plan_render_again(job: rows.JobRow, tasks: list[rows.TaskRow], all_rows: list[rows.JobRow]):
    return render_again.plan(
        job, tasks, all_rows,
        tasks_of=sources.tasks_of,
        context_of=lambda row: rows.read_job_context(row.data_dir, row.arguments),
        exists=Path.exists,
    )


def _carry_out_render_again(the_plan: render_again.Plan) -> bool:
    """Carry out Render again; True when a local batch has work again."""
    render_again.carry_out(
        the_plan,
        delete=lambda path: path.unlink(missing_ok=True),
        requeue=sources.requeue,
        wait=sources.pend,
    )
    return any(part.row.source == rows.LOCAL for part in the_plan.parts)


def _plan_run_here(job_id: str):
    from tumblepipe.farm.manager import run_here
    return run_here.plan(deadline_jobs.fetch_job_docs(), job_id)


def _set_worker_lists(job_ids: list[str], deny: list[str], allow: list[str]) -> tuple[int, int]:
    """Apply the dialog's changes to the jobs' lists as the farm has them
    now: ``(jobs changed, jobs left out)`` (``workers.plan``)."""
    wanted = set(job_ids)
    fresh = {row.id: row.worker_list for row in deadline_jobs.fetch_jobs() if row.id in wanted}
    the_plan = workers.plan(fresh, deny, allow)
    return deadline_jobs.set_worker_lists(the_plan), len(the_plan.blocked)


def _load_layout() -> dict:
    """The Farm Manager's remembered layout (``PipelinePrefs.farm_manager``);
    {} when the prefs cannot be read, so the window opens as by default."""
    try:
        from tumblepipe.asset_browser.prefs import load_prefs
        return dict(load_prefs().farm_manager)
    except Exception:
        log.warning('Farm Manager: could not read its layout', exc_info=True)
        return {}


def _load_presets() -> list[priority.Preset]:
    """The active project's priority presets (``config.farm``)."""
    from tumblepipe.config import farm
    return priority.presets(farm.list_priority_presets())


def _farm_cleanup(chosen: list[cleanup.Removal], kind: str) -> tuple[cleanup.Cleaned, int]:
    """Delete the confirmed farm batches that still qualify on a fresh read:
    ``(what was deleted, how many confirmed batches were left)``."""
    again = cleanup.recheck(deadline_jobs.fetch_jobs(), chosen, kind)
    return cleanup.delete_farm(again, deadline_jobs.control), len(chosen) - len(again)


def _open_folder_of(path: str) -> None:
    """Open the folder an output is written to (an image sequence's ``####``
    pattern included): ``frames_preview.output_folder``, where *Preview in
    Cinedex* looks for the frames too."""
    desktop.open_in_file_browser(frames_preview.output_folder(path))


def _html(text: str) -> str:
    from html import escape
    return escape(text or '')


def _copy(text: str) -> None:
    QApplication.clipboard().setText(text or '')


def _identity() -> tuple[str, str]:
    """``(pipeline user, project name)``; '' for whichever this session has not got."""
    user = project = ''
    try:
        from tumblepipe.api import get_user_name
        user = get_user_name() or ''
    except Exception:
        log.debug('No pipeline user for the Farm Manager', exc_info=True)
    try:
        from tumblepipe.api import get_project_name
        project = get_project_name() or ''
    except Exception:
        log.debug('No project for the Farm Manager', exc_info=True)
    return user, project


# ── opening it ────────────────────────────────────────────

_WINDOW: ManagerWindow | None = None


def show_manager(
    parent: QWidget | None = None, source: str | None = None, select: str = '',
    ) -> ManagerWindow:
    """Show the Farm Manager, bringing the open one to the front instead of
    opening a second (restored when it was minimised:
    ``util.window_front``); with ``select``, that job selected
    (:meth:`ManagerWindow.select_job`)."""
    from tumblepipe.util.window_front import bring_to_front

    global _WINDOW
    if _WINDOW is not None:
        try:
            if source is not None:
                _WINDOW.set_source(source)
            bring_to_front(_WINDOW)
            if select:
                _WINDOW.select_job(select)
            return _WINDOW
        except RuntimeError:
            _WINDOW = None  # Its C++ side was deleted on close.
    window = ManagerWindow(parent, source)
    window.destroyed.connect(_forget)
    _WINDOW = window
    bring_to_front(window)
    if select:
        window.select_job(select)
    return window


def _forget(*_args) -> None:
    global _WINDOW
    _WINDOW = None
