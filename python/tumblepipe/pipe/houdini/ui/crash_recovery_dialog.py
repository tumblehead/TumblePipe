"""The Recover Crashed Workfile window (#123).

Lists the crash files Houdini saved (``pipe.crash_files``), newest first,
one per workfile, with the workfile each came from and when. The window
opens at once and reads the crash folder and the project's workspaces on a
worker thread, saying so while it does. What the buttons do is handed in
(:class:`Actions`), so the window has no ``hou`` in it and runs offscreen in
``scripts/verify_crash_recovery.py``.
"""

from __future__ import annotations

import threading
import time
from dataclasses import dataclass
from datetime import datetime
from typing import Callable, Optional

from PySide6.QtCore import Qt, Signal
from PySide6.QtWidgets import (
    QDialog,
    QHBoxLayout,
    QLabel,
    QPushButton,
    QTreeWidget,
    QTreeWidgetItem,
    QVBoxLayout,
)

from tumblepipe.pipe.crash_files import CrashRow

COLUMNS = ("Workfile", "Entity", "Department", "Crashed", "Since the crash")

INTRO = (
    "When Houdini crashes it saves the open scene as a crash file. "
    "Recover opens the one you pick and saves it as the next version of "
    "the workfile it came from. The crash file stays where it is."
)


@dataclass(frozen=True)
class Actions:
    """What the window's buttons do with the chosen row. Each runs on the
    main thread; a raise is shown by the caller's boundary."""

    recover: Callable[[CrashRow], object]
    open_as_is: Callable[[CrashRow], object]
    show_in_folder: Callable[[CrashRow], object]


def crashed_text(mtime: float, now: float) -> str:
    """When a crash file was written: ``Today 14:32``, ``Yesterday 09:05``
    or ``2026-11-28 14:32``."""
    when = datetime.fromtimestamp(mtime)
    today = datetime.fromtimestamp(now).date()
    clock = when.strftime("%H:%M")
    days = (today - when.date()).days
    if days == 0:
        return f"Today {clock}"
    if days == 1:
        return f"Yesterday {clock}"
    return when.strftime("%Y-%m-%d %H:%M")


def since_text(row: CrashRow) -> str:
    """What happened to the workfile since the crash, in a few words."""
    if row.workfile is None:
        if row.crash.name.stem == "untitled":
            return "An untitled scene"
        return "No workfile of this project"
    if row.unsaved:
        return "Not saved since"
    return f"{row.saved.version} saved after it"


def row_texts(row: CrashRow, now: float) -> tuple:
    """The row's cells, in :data:`COLUMNS` order."""
    workfile = row.workfile
    return (
        row.crash.name.stem,
        "" if workfile is None else "/".join(workfile.entity_uri.segments),
        "" if workfile is None else workfile.department,
        crashed_text(row.crash.mtime, now),
        since_text(row),
    )


class CrashRecoveryDialog(QDialog):
    """The crash files, and Recover / Open As Is / Show in Folder."""

    # (rows, error): from the scan's worker thread to this, queued.
    _scanned = Signal(object, object)

    def __init__(
        self,
        scan: Callable[[], list],
        actions: Actions,
        folder: str,
        parent=None,
        now: Callable[[], float] = time.time,
    ):
        super().__init__(parent)
        self.setWindowTitle("Recover Crashed Workfile")
        self.setAttribute(Qt.WidgetAttribute.WA_DeleteOnClose)
        self._scan = scan
        self._actions = actions
        self._folder = folder
        self._now = now
        self._rows: list = []
        self._scanning = False

        layout = QVBoxLayout(self)
        intro = QLabel(INTRO)
        intro.setWordWrap(True)
        layout.addWidget(intro)

        self.status = QLabel()
        self.status.setWordWrap(True)
        self.status.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        layout.addWidget(self.status)

        self.tree = QTreeWidget(self)
        self.tree.setColumnCount(len(COLUMNS))
        self.tree.setHeaderLabels(list(COLUMNS))
        self.tree.setRootIsDecorated(False)
        self.tree.setUniformRowHeights(True)
        self.tree.itemSelectionChanged.connect(self._update_buttons)
        self.tree.itemDoubleClicked.connect(lambda *_: self._recover())
        layout.addWidget(self.tree, 1)

        buttons = QHBoxLayout()
        self.recover_button = QPushButton("Recover as New Version")
        self.recover_button.setDefault(True)
        self.recover_button.setToolTip(
            "Open the crash file and save it as the next version of its "
            "workfile's department."
        )
        self.open_button = QPushButton("Open As Is")
        self.open_button.setToolTip(
            "Open the crash file without saving anything. New from Current "
            "in the Asset Browser saves it as a workfile later."
        )
        self.folder_button = QPushButton("Show in Folder")
        self.refresh_button = QPushButton("Refresh")
        close_button = QPushButton("Close")
        self.recover_button.clicked.connect(self._recover)
        self.open_button.clicked.connect(self._open_as_is)
        self.folder_button.clicked.connect(self._show_in_folder)
        self.refresh_button.clicked.connect(self.refresh)
        close_button.clicked.connect(self.close)
        buttons.addWidget(self.recover_button)
        buttons.addWidget(self.open_button)
        buttons.addWidget(self.folder_button)
        buttons.addStretch(1)
        buttons.addWidget(self.refresh_button)
        buttons.addWidget(close_button)
        layout.addLayout(buttons)

        self._scanned.connect(self._on_scanned)
        self.resize(820, 360)
        self.refresh()

    # ── scanning ─────────────────────────────────────────────────────────
    def refresh(self) -> None:
        """Read the crash folder again, on a worker thread."""
        if self._scanning:
            return
        self._scanning = True
        self.status.setText(f"Looking for crash files in {self._folder} …")
        self.refresh_button.setEnabled(False)
        self._update_buttons()
        threading.Thread(
            target=self._run_scan, name="th-bg: crash files", daemon=True,
        ).start()

    def _run_scan(self) -> None:
        try:
            rows, error = self._scan(), None
        except Exception as exc:  # noqa: BLE001  shown in the window
            rows, error = [], exc
        try:
            self._scanned.emit(rows, error)
        except RuntimeError:
            pass  # the window closed while the scan ran

    def _on_scanned(self, rows, error) -> None:
        self._scanning = False
        self.refresh_button.setEnabled(True)
        self._rows = list(rows)
        self.tree.clear()
        now = self._now()
        for index, row in enumerate(self._rows):
            item = QTreeWidgetItem(list(row_texts(row, now)))
            item.setData(0, Qt.ItemDataRole.UserRole, index)
            item.setToolTip(0, str(row.crash.path))
            self.tree.addTopLevelItem(item)
        for column in range(len(COLUMNS)):
            self.tree.resizeColumnToContents(column)
        if error is not None:
            self.status.setText(
                f"Could not read the crash files in {self._folder}: "
                f"{type(error).__name__}: {error}"
            )
        elif not self._rows:
            self.status.setText(f"No crash files in {self._folder}.")
        else:
            count = len(self._rows)
            self.status.setText(
                f"{count} crash file{'s' if count != 1 else ''} in "
                f"{self._folder}, newest first."
            )
        if self._rows:
            self.tree.setCurrentItem(self.tree.topLevelItem(0))
        self._update_buttons()

    # ── actions ──────────────────────────────────────────────────────────
    def selected_row(self) -> Optional[CrashRow]:
        item = self.tree.currentItem()
        if item is None or not item.isSelected():
            return None
        index = item.data(0, Qt.ItemDataRole.UserRole)
        if not isinstance(index, int) or not 0 <= index < len(self._rows):
            return None
        return self._rows[index]

    def _update_buttons(self) -> None:
        row = None if self._scanning else self.selected_row()
        self.recover_button.setEnabled(row is not None and row.workfile is not None)
        self.open_button.setEnabled(row is not None)
        self.folder_button.setEnabled(row is not None)
        if row is not None and row.workfile is None:
            self.recover_button.setToolTip(
                "This crash file is not of a workfile in this project; "
                "Open As Is opens it."
            )
        else:
            self.recover_button.setToolTip(
                "Open the crash file and save it as the next version of its "
                "workfile's department."
            )

    def _run(self, action: Callable[[CrashRow], object], closes: bool) -> None:
        row = self.selected_row()
        if row is None:
            return
        result = action(row)
        # An action that went ahead changed the open scene: the window has
        # done its job. One the artist cancelled (None) leaves it open.
        if closes and result is not None:
            self.close()

    def _recover(self) -> None:
        row = self.selected_row()
        if row is None or row.workfile is None:
            return
        self._run(self._actions.recover, closes=True)

    def _open_as_is(self) -> None:
        self._run(self._actions.open_as_is, closes=True)

    def _show_in_folder(self) -> None:
        self._run(self._actions.show_in_folder, closes=False)
