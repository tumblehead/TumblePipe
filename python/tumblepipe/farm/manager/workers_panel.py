"""The Farm Manager's Workers panel and its Workers… dialog (#144).

The panel lists the farm's workers (``workers.WorkerRow``, read by
``deadline_jobs.fetch_workers`` off the GUI thread while the panel is shown):
name, state, the job and task each renders, pools and groups. The dialog
edits which workers may take the selected farm jobs (``workers.plan``).
"""

from __future__ import annotations

from PySide6.QtCore import QSize, Qt
from PySide6.QtGui import QColor, QIcon, QPainter, QPixmap
from PySide6.QtWidgets import (
    QAbstractItemView, QApplication, QDialog, QDialogButtonBox, QHBoxLayout, QHeaderView, QLabel,
    QMenu, QPushButton, QTreeWidget, QTreeWidgetItem, QVBoxLayout, QWidget,
)

from tumbletrove.asset_browser.core.theme import (
    DANGER, TEXT_DIM, TEXT_PRIMARY, TEXT_SECONDARY, WARNING, scaled,
)

from tumblepipe.farm.manager import workers

# Worker columns.
W_NAME, W_STATE, W_JOB, W_TASK, W_PROGRESS, W_POOLS, W_GROUPS = range(7)
WORKER_HEADERS = ['Worker', 'State', 'Job', 'Task', 'Progress', 'Pools', 'Groups']

# The state dots, as the job list colours its states.
STATE_COLOURS = {
    'rendering': '#7fb2f0',
    'startingjob': '#7fb2f0',
    'idle': '#4f8f7a',
    'stalled': DANGER,
    'offline': TEXT_DIM,
    'housecleaning': WARNING,
    workers.DISABLED.lower(): '#b48ad8',
}
_DOT_SIZE = 10  # At UI scale 1: scaled when drawn.
_DOTS: dict[tuple[str, int], QIcon] = {}


def state_colour(state: str) -> str:
    return STATE_COLOURS.get(state.replace(' ', '').lower(), TEXT_SECONDARY)


def state_dot(state: str) -> QIcon:
    colour = state_colour(state)
    size = scaled(_DOT_SIZE)
    icon = _DOTS.get((colour, size))
    if icon is None:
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
        icon = _DOTS[(colour, size)] = QIcon(pixmap)
    return icon


class WorkersPanel(QWidget):
    """The farm's workers, refreshed in place (selection survives)."""

    def __init__(self, header_height: int, label_style: str, parent: QWidget | None = None) -> None:
        """``header_height`` is already in the UI scale; the window sets
        :attr:`head` to the height its other panes' headers share."""
        super().__init__(parent)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(0, 0, 0, 0)
        layout.setSpacing(scaled(4))
        head = QWidget()
        head.setFixedHeight(header_height)
        self.head = head
        head_layout = QHBoxLayout(head)
        head_layout.setContentsMargins(0, 0, 0, 0)
        self._label = QLabel('Workers')
        self._label.setStyleSheet(label_style)
        head_layout.addWidget(self._label, 1)
        layout.addWidget(head)
        tree = QTreeWidget()
        tree.setColumnCount(len(WORKER_HEADERS))
        tree.setHeaderLabels(WORKER_HEADERS)
        tree.setRootIsDecorated(False)
        tree.setAlternatingRowColors(True)
        tree.setUniformRowHeights(True)
        side = scaled(16)  # The state dots: Qt's 16 px icon, in the UI scale.
        tree.setIconSize(QSize(side, side))
        tree.setSelectionMode(QAbstractItemView.ExtendedSelection)
        header = tree.header()
        for column in (W_NAME, W_STATE, W_TASK, W_PROGRESS):
            header.setSectionResizeMode(column, QHeaderView.ResizeToContents)
        header.setSectionResizeMode(W_JOB, QHeaderView.Stretch)
        header.setStretchLastSection(False)
        tree.setContextMenuPolicy(Qt.CustomContextMenu)
        tree.customContextMenuRequested.connect(self._on_menu)
        layout.addWidget(tree, 1)
        self._tree = tree
        self._items: dict[str, QTreeWidgetItem] = {}
        self.rows: list[workers.WorkerRow] = []

    def set_note(self, text: str) -> None:
        """The header's line: how many workers and what they do, or why there are none."""
        self._label.setText(text)

    def set_rows(self, found: list[workers.WorkerRow]) -> None:
        self.rows = list(found)
        tree = self._tree
        tree.setUpdatesEnabled(False)
        try:
            wanted = {row.name for row in found}
            for name in [n for n in self._items if n not in wanted]:
                item = self._items.pop(name)
                tree.takeTopLevelItem(tree.indexOfTopLevelItem(item))
            for position, row in enumerate(found):
                item = self._items.get(row.name)
                if item is None:
                    item = QTreeWidgetItem()
                    self._items[row.name] = item
                    tree.insertTopLevelItem(position, item)
                elif tree.indexOfTopLevelItem(item) != position:
                    selected = item.isSelected()
                    tree.takeTopLevelItem(tree.indexOfTopLevelItem(item))
                    tree.insertTopLevelItem(position, item)
                    item.setSelected(selected)
                self._fill(item, row)
        finally:
            tree.setUpdatesEnabled(True)
        rendering = sum(1 for row in found if row.enabled and row.state.lower() == 'rendering')
        idle = sum(1 for row in found if row.enabled and row.state.lower() == 'idle')
        self.set_note(
            f"Workers: {len(found)} · {rendering} rendering · {idle} idle" if found
            else 'Workers: none on the farm'
        )

    @staticmethod
    def _fill(item: QTreeWidgetItem, row: workers.WorkerRow) -> None:
        state = workers.state_text(row)
        item.setText(W_NAME, row.name)
        item.setIcon(W_NAME, state_dot(state))
        item.setText(W_STATE, state)
        item.setToolTip(W_STATE, row.message)
        item.setText(W_JOB, row.job)
        item.setToolTip(W_JOB, f'{row.job}\n{row.user}\n{row.job_id}'.strip() if row.job else '')
        item.setText(W_TASK, row.task)
        item.setText(W_PROGRESS, row.progress)
        item.setText(W_POOLS, ', '.join(row.pools))
        item.setText(W_GROUPS, ', '.join(row.groups))
        # A worker that takes no work recedes, as finished jobs do.
        away = state.lower() in ('offline', workers.DISABLED.lower())
        for column in range(len(WORKER_HEADERS)):
            colour = TEXT_DIM if away else TEXT_PRIMARY if column in (W_NAME, W_JOB) else TEXT_SECONDARY
            item.setForeground(column, QColor(colour))

    def selected_names(self) -> list[str]:
        return [item.text(W_NAME) for item in self._tree.selectedItems()]

    def _on_menu(self, position) -> None:
        names = self.selected_names()
        if not names:
            return
        menu = QMenu(self)
        menu.addAction('Copy name' if len(names) == 1 else 'Copy names',
                       lambda: QApplication.clipboard().setText('\n'.join(names)))
        menu.exec(self._tree.viewport().mapToGlobal(position))


class WorkerListDialog(QDialog):
    """Which workers may take the selected farm jobs: a tick per worker,
    partly ticked where the jobs differ. OK sends only the ticks changed
    (``changes``), so each job keeps the rest of its own list."""

    def __init__(self, jobs: list[tuple[str, workers.WorkerList]], names: list[str],
                 parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setWindowTitle('Workers')
        self.setMinimumSize(scaled(420), scaled(480))
        self._lists = [listed for _name, listed in jobs]
        layout = QVBoxLayout(self)
        intro = QLabel(
            f'Which workers may take {"this job" if len(jobs) == 1 else f"these {len(jobs)} jobs"}. '
            'Untick a worker to keep it off; a partly ticked worker may take some of them, and '
            'stays as it is unless you tick or untick it.'
        )
        intro.setWordWrap(True)
        layout.addWidget(intro)
        if len(jobs) > 1:
            shown = ', '.join(name for name, _listed in jobs[:4])
            more = f' and {len(jobs) - 4} more' if len(jobs) > 4 else ''
            names_label = QLabel(shown + more)
            names_label.setStyleSheet(f'color: {TEXT_SECONDARY};')
            names_label.setWordWrap(True)
            layout.addWidget(names_label)
        self._tree = QTreeWidget()
        self._tree.setHeaderLabels(['Worker', 'Now'])
        self._tree.setRootIsDecorated(False)
        self._tree.header().setSectionResizeMode(0, QHeaderView.Stretch)
        self._tree.header().setStretchLastSection(False)
        self._tree.header().setSectionResizeMode(1, QHeaderView.ResizeToContents)
        self._before: dict[str, bool | None] = {}
        self._items: dict[str, QTreeWidgetItem] = {}
        for name in names:
            state = workers.checked_state(self._lists, name)
            self._before[name] = state
            item = QTreeWidgetItem([name, _now_text(state)])
            item.setFlags(item.flags() | Qt.ItemIsUserCheckable)
            if state is None:
                item.setFlags(item.flags() | Qt.ItemIsAutoTristate)
            item.setCheckState(0, Qt.PartiallyChecked if state is None
                               else Qt.Checked if state else Qt.Unchecked)
            self._tree.addTopLevelItem(item)
            self._items[name] = item
        self._tree.itemChanged.connect(self._update)
        layout.addWidget(self._tree, 1)
        bar = QHBoxLayout()
        tick_all = QPushButton('Tick all')
        tick_all.clicked.connect(lambda: self._set_all(Qt.Checked))
        untick_all = QPushButton('Untick all')
        untick_all.clicked.connect(lambda: self._set_all(Qt.Unchecked))
        bar.addWidget(tick_all)
        bar.addWidget(untick_all)
        bar.addStretch(1)
        layout.addLayout(bar)
        self._warning = QLabel()
        self._warning.setWordWrap(True)
        self._warning.setStyleSheet(f'color: {DANGER};')
        layout.addWidget(self._warning)
        self._buttons = QDialogButtonBox(QDialogButtonBox.Ok | QDialogButtonBox.Cancel)
        self._buttons.accepted.connect(self.accept)
        self._buttons.rejected.connect(self.reject)
        layout.addWidget(self._buttons)
        self._update()

    def _set_all(self, state) -> None:
        for item in self._items.values():
            item.setCheckState(0, state)

    def ticks(self) -> dict[str, bool | None]:
        out = {}
        for name, item in self._items.items():
            state = item.checkState(0)
            out[name] = None if state == Qt.PartiallyChecked else state == Qt.Checked
        return out

    def changes(self) -> tuple[list[str], list[str]]:
        """``(deny, allow)``: the workers whose tick changed."""
        return workers.changes(self._before, self.ticks())

    def _update(self, *_args) -> None:
        deny, allow = self.changes()
        blocked = workers.plan(dict(enumerate(self._lists)), deny, allow).blocked
        ok = self._buttons.button(QDialogButtonBox.Ok)
        if blocked:
            self._warning.setText(
                f'{len(blocked)} of the jobs would be left with no worker that may take it: '
                'tick at least one of its workers.'
            )
        else:
            self._warning.setText('')
        ok.setEnabled(not blocked and bool(deny or allow))


def _now_text(state: bool | None) -> str:
    if state is None:
        return 'some jobs'
    return 'may take' if state else 'kept off'
