"""Farm Submit's Workers... dialog (#144): which workers may take each step's jobs.

A step a row (``farm.worker_lists.STEPS``), a tick per farm worker: ticked
may take the step's jobs. A step is either *every worker but the unticked
ones* (a deny list: a worker added to the farm later may take it) or *only
the ticked ones* (an allow list). The farm's workers are read off the GUI
thread (``farm.manager.deadline_jobs.fetch_workers``) once the dialog is
open; until they come, and if they cannot be read, the workers the lists
already name are shown.
"""

from __future__ import annotations

import logging
from concurrent.futures import Future, ThreadPoolExecutor
from typing import Callable

from PySide6.QtCore import Qt, QTimer
from PySide6.QtGui import QColor
from PySide6.QtWidgets import (
    QComboBox, QDialog, QDialogButtonBox, QHBoxLayout, QHeaderView, QLabel, QListWidget,
    QListWidgetItem, QPushButton, QTreeWidget, QTreeWidgetItem, QVBoxLayout, QWidget,
)

from tumbletrove.asset_browser.core.theme import DANGER, TEXT_DIM, TEXT_PRIMARY, TEXT_SECONDARY

from tumblepipe.farm import worker_lists
from tumblepipe.farm.manager.workers import WorkerList, WorkerRow, state_text

log = logging.getLogger(__name__)

# The kind of a step's list, as the combo offers it.
DENY, ALLOW = False, True
KIND_LABELS = (
    (DENY, 'Every worker but the unticked ones'),
    (ALLOW, 'Only the ticked workers'),
)
KIND_TIPS = {
    DENY: 'A deny list: workers added to the farm later may take these jobs too.',
    ALLOW: 'An allow list: only the ticked workers take these jobs, never one added later.',
}
NOT_ON_FARM = 'not on the farm'
POLL_MS = 100


def _fetch_workers() -> list[WorkerRow]:
    from tumblepipe.farm.manager import deadline_jobs
    return deadline_jobs.fetch_workers()


class WorkersDialog(QDialog):
    """Edit ``lists`` (``{step: WorkerList}``); :meth:`lists` is the result."""

    def __init__(
        self,
        lists: dict[str, WorkerList],
        parent: QWidget | None = None,
        fetch: Callable[[], list[WorkerRow]] | None = None,
    ) -> None:
        super().__init__(parent)
        self.setWindowTitle('Workers')
        self.setMinimumSize(640, 460)
        self._lists: dict[str, WorkerList | None] = {key: lists.get(key) for key in worker_lists.STEP_KEYS}
        self._kinds: dict[str, bool] = {
            key: bool(listed is not None and listed.allow) for key, listed in self._lists.items()
        }
        self._ticks: dict[str, dict[str, bool]] = {}
        self._rows: dict[str, WorkerRow] = {}
        self._names = worker_lists.dialog_names([], lists)
        self._step = worker_lists.STEP_KEYS[0]
        self._filling = False

        layout = QVBoxLayout(self)
        intro = QLabel(
            "Which of the farm's workers may take each step's jobs. The jobs are submitted "
            'with these lists, and the jobs they submit later (the renders after a stage, '
            'the comp after a render) follow the same ones.'
        )
        intro.setWordWrap(True)
        layout.addWidget(intro)

        body = QHBoxLayout()
        self._steps = QListWidget()
        self._steps.setFixedWidth(200)
        for step in worker_lists.STEPS:
            item = QListWidgetItem(step.label)
            item.setData(Qt.UserRole, step.key)
            item.setToolTip(step.tip)
            self._steps.addItem(item)
        self._steps.currentRowChanged.connect(self._on_step)
        body.addWidget(self._steps)

        right = QVBoxLayout()
        self._kind = QComboBox()
        for value, label in KIND_LABELS:
            self._kind.addItem(label, value)
            self._kind.setItemData(self._kind.count() - 1, KIND_TIPS[value], Qt.ToolTipRole)
        self._kind.currentIndexChanged.connect(self._on_kind)
        right.addWidget(self._kind)
        self._note = QLabel()
        self._note.setStyleSheet(f'color: {TEXT_SECONDARY};')
        self._note.setWordWrap(True)
        right.addWidget(self._note)
        self._tree = QTreeWidget()
        self._tree.setHeaderLabels(['Worker', 'State'])
        self._tree.setRootIsDecorated(False)
        self._tree.header().setSectionResizeMode(0, QHeaderView.Stretch)
        self._tree.header().setStretchLastSection(False)
        self._tree.header().setSectionResizeMode(1, QHeaderView.ResizeToContents)
        self._tree.itemChanged.connect(self._on_tick)
        right.addWidget(self._tree, 1)
        bar = QHBoxLayout()
        tick_all = QPushButton('Tick all')
        tick_all.clicked.connect(lambda: self._set_all(True))
        untick_all = QPushButton('Untick all')
        untick_all.clicked.connect(lambda: self._set_all(False))
        clear = QPushButton('Every worker')
        clear.setToolTip('No list for this step: every worker may take its jobs')
        clear.clicked.connect(self._clear_step)
        bar.addWidget(tick_all)
        bar.addWidget(untick_all)
        bar.addWidget(clear)
        bar.addStretch(1)
        right.addLayout(bar)
        body.addLayout(right, 1)
        layout.addLayout(body, 1)

        self._warning = QLabel()
        self._warning.setWordWrap(True)
        self._warning.setStyleSheet(f'color: {DANGER};')
        layout.addWidget(self._warning)
        self._buttons = QDialogButtonBox(QDialogButtonBox.Ok | QDialogButtonBox.Cancel)
        self._buttons.accepted.connect(self.accept)
        self._buttons.rejected.connect(self.reject)
        layout.addWidget(self._buttons)

        for key in worker_lists.STEP_KEYS:
            self._ticks[key] = worker_lists.ticks(self._lists[key], self._names)
        self._loading = True
        self._note.setText("Reading the farm's workers…")
        self._executor = ThreadPoolExecutor(max_workers=1, thread_name_prefix='submit-workers')
        self._future: Future = self._executor.submit(fetch or _fetch_workers)
        self._poll = QTimer(self, interval=POLL_MS, timeout=self._drain)
        self._poll.start()
        self._steps.setCurrentRow(0)
        self._update()

    # ── the farm's workers ─────────────────────────────────

    def _drain(self) -> None:
        if not self._future.done():
            return
        self._poll.stop()
        self._loading = False
        try:
            found = list(self._future.result())
        except Exception as error:
            log.warning("Farm Submit: reading the farm's workers failed", exc_info=error)
            self._note.setText(f"Could not read the farm's workers: {error}")
            self._fill()
            return
        self._rows = {row.name.casefold(): row for row in found}
        self._set_names(worker_lists.dialog_names([row.name for row in found], self.lists()))
        self._note.setText('' if found else 'The farm lists no workers.')

    def _set_names(self, names: list[str]) -> None:
        """List ``names``: each step keeps its list (a worker new to the
        dialog is ticked under a deny list, unticked under an allow list)."""
        self._names = names
        for key in worker_lists.STEP_KEYS:
            ticked = self._ticks[key]
            new = not self._kinds[key]
            self._ticks[key] = {name: ticked.get(name, new) for name in names}
        self._fill()

    def is_loading(self) -> bool:
        return self._loading

    # ── one step ──────────────────────────────────────────

    def _on_step(self, row: int) -> None:
        if row < 0:
            return
        self._step = worker_lists.STEP_KEYS[row]
        self._fill()

    def _fill(self) -> None:
        self._filling = True
        try:
            self._kind.setCurrentIndex(self._kind.findData(self._kinds[self._step]))
            self._kind.setToolTip(KIND_TIPS[self._kinds[self._step]])
            self._tree.clear()
            for name in self._names:
                row = self._rows.get(name.casefold())
                state = state_text(row) if row is not None else ('' if self._loading else NOT_ON_FARM)
                item = QTreeWidgetItem([name, state])
                item.setFlags(item.flags() | Qt.ItemIsUserCheckable)
                item.setCheckState(0, Qt.Checked if self._ticks[self._step].get(name, True) else Qt.Unchecked)
                if row is None and not self._loading:
                    item.setForeground(1, QColor(TEXT_DIM))
                    item.setToolTip(0, 'A list names this worker, but the farm does not list it')
                self._tree.addTopLevelItem(item)
        finally:
            self._filling = False
        self._update()

    def _on_kind(self, index: int) -> None:
        if self._filling or index < 0:
            return
        self._kinds[self._step] = bool(self._kind.currentData())
        self._kind.setToolTip(KIND_TIPS[self._kinds[self._step]])
        self._update()

    def _on_tick(self, item: QTreeWidgetItem, column: int) -> None:
        if self._filling or column != 0:
            return
        self._ticks[self._step][item.text(0)] = item.checkState(0) == Qt.Checked
        self._update()

    def _set_all(self, on: bool) -> None:
        self._ticks[self._step] = {name: on for name in self._names}
        self._fill()

    def _clear_step(self) -> None:
        self._kinds[self._step] = DENY
        self._ticks[self._step] = {name: True for name in self._names}
        self._fill()

    def select_step(self, key: str) -> None:
        self._steps.setCurrentRow(worker_lists.STEP_KEYS.index(key))

    def set_kind(self, allow: bool) -> None:
        self._kind.setCurrentIndex(self._kind.findData(allow))

    def set_tick(self, name: str, on: bool) -> None:
        for index in range(self._tree.topLevelItemCount()):
            item = self._tree.topLevelItem(index)
            if item.text(0) == name:
                item.setCheckState(0, Qt.Checked if on else Qt.Unchecked)

    # ── the result ─────────────────────────────────────────

    def _step_list(self, key: str) -> WorkerList | None:
        return worker_lists.from_ticks(self._ticks[key], self._kinds[key])

    def blocked_steps(self) -> list[str]:
        """Steps no worker could take: an allow list with nothing ticked."""
        out = []
        for key in worker_lists.STEP_KEYS:
            listed = self._step_list(key)
            if listed is not None and listed.allow and not listed.workers:
                out.append(key)
        return out

    def lists(self) -> dict[str, WorkerList]:
        """The steps' lists, as a submission carries them."""
        return worker_lists.normalize(worker_lists.to_json({
            key: listed for key in worker_lists.STEP_KEYS
            if (listed := self._step_list(key)) is not None
        }))

    def _update(self) -> None:
        lists = self.lists()
        labels = {step.key: step.label for step in worker_lists.STEPS}
        for index, key in enumerate(worker_lists.STEP_KEYS):
            item = self._steps.item(index)
            listed = lists.get(key)
            item.setText(labels[key] + ('' if listed is None else f'\n{worker_lists.describe(listed)}'))
            item.setForeground(QColor(TEXT_PRIMARY if listed is not None else TEXT_SECONDARY))
        blocked = self.blocked_steps()
        if blocked:
            self._warning.setText(
                'No worker would take ' + ', '.join(labels[k] for k in blocked)
                + ': tick a worker, or let every worker but the unticked ones take it.'
            )
        else:
            self._warning.setText('')
        self._buttons.button(QDialogButtonBox.Ok).setEnabled(not blocked)

    def done(self, result: int) -> None:
        self._poll.stop()
        self._executor.shutdown(wait=False, cancel_futures=True)
        super().done(result)



