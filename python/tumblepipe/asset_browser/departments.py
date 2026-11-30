"""Department pool editor for one project.

The pool (``departments:/<context>/<name>``) has always been editable —
``tumblepipe.config.department`` has had add/remove/enable/flag setters for
as long as it has existed — but nothing in the UI called them, so adding a
department meant hand-editing JSON in the Database Editor. This is that
front-end.

The one thing this editor must get right is **order**. A department's
position in the pool is the pipeline order:

* the staged build sublayers departments in ``reversed()`` pool order, so
  later in the pool = stronger USD layer;
* "downstream" is ``names[index + 1:]`` — the Downstream Exports menu,
  import_shot's exclusion, the publish task graph;
* AOV precedence ranks by pool index.

So reordering an established pool restages composition for every existing
entity, and the editor says so before it commits.

The editor is a table (#122): flags tick and short labels type in place,
rows drag to a new place, several departments are added in one go, and a
Work column counts the shots and assets with work in each department, on
a worker thread. The parts that need no widget (the names typed, the
writes Apply makes) are ``config.department_pool``; the count is
``pipe.department_work``.

The pool editor sits inline on the Projects settings page; the per-entity
assignment dialog (:class:`EntityDepartmentsDialog`) opens from a card. Both
live in their own module so their PySide6 import cost is paid only when the
settings page or a card's menu actually needs them.
"""

from __future__ import annotations

import threading

from PySide6.QtCore import QObject, Qt, QTimer, Signal
from PySide6.QtGui import QColor, QFont
from PySide6.QtWidgets import (
    QAbstractItemView, QCheckBox, QComboBox, QDialog, QHBoxLayout,
    QHeaderView, QLabel, QLineEdit, QMessageBox, QPushButton, QTableWidget,
    QTableWidgetItem, QVBoxLayout, QWidget,
)

from tumblepipe.config import department_pool as pool_mod
from tumblepipe.config.department_pool import Entry
from tumblepipe.pipe.houdini.ui.report import report_failure
from tumbletrove.asset_browser.core.theme import (
    ACCENT, BG_MID, BORDER, BUTTON_GHOST_STYLE, BUTTON_PRIMARY_STYLE,
    COMBO_STYLE, FONT_FAMILY, FONT_SMALL, TEXT_DIM, TEXT_PRIMARY, scaled,
)

CONTEXTS = ("shots", "assets", "render")
#: The contexts whose departments have workfiles and exports to count.
WORK_CONTEXTS = ("shots", "assets")


# Readable rows on the dark settings surface. Without an explicit colour the
# items fell back to Houdini's palette, which drew them a dim brown that was
# hard to read, selected or not.
LIST_STYLE = (
    f"QListWidget {{ background-color: transparent; color: {TEXT_PRIMARY}; "
    f"border: 1px solid {BORDER}; "
    f'font-family: "{FONT_FAMILY}"; font-size: {FONT_SMALL}px; }} '
    f"QListWidget::item {{ padding: 4px 8px; }} "
    f"QListWidget::item:selected {{ background-color: {ACCENT}; color: white; }}"
)
TABLE_STYLE = (
    f"QTableWidget {{ background-color: transparent; color: {TEXT_PRIMARY}; "
    f"border: 1px solid {BORDER}; gridline-color: {BG_MID}; "
    f'font-family: "{FONT_FAMILY}"; font-size: {FONT_SMALL}px; }} '
    f"QTableWidget::item {{ padding: 2px 6px; }} "
    f"QTableWidget::item:selected {{ background-color: {ACCENT}; color: white; }}"
)

# The shared button styles have no disabled look, and a read-only pool's
# Add/Remove must not read as clickable.
_DISABLED = (
    f"QPushButton:disabled {{ color: {TEXT_DIM}; border-color: {BG_MID}; "
    f"background-color: transparent; }}"
)
GHOST_STYLE = BUTTON_GHOST_STYLE + _DISABLED
_PRIMARY = BUTTON_PRIMARY_STYLE + _DISABLED
_HINT = (
    f'font-family: "{FONT_FAMILY}"; font-size: {FONT_SMALL}px; '
    f"color: {TEXT_DIM}; border: none; background: transparent;"
)

# The table's columns: the name, the short label, a tick per flag, the work.
NAME, SHORT = "name", "short"
FLAG_COLUMNS = ("enabled", "publishable", "renderable", "independent", "generated")
WORK = "work"
COLUMNS = (NAME, SHORT, *FLAG_COLUMNS, WORK)
_HEADERS = {
    NAME: ("Department", "The department's name: a folder in every workfile "
           "and export path, so it is not renamed here."),
    SHORT: ("Short", "Optional short label (e.g. mdl) for cards and decks. "
            "Double-click to type it."),
    "enabled": ("Enabled", "Off retires the department: it disappears from "
                "every menu, deck and job graph, but its workfiles and exports "
                "stay on disk. This is the safe way to drop a department you no "
                "longer use."),
    "publishable": ("Publishable", "The department exports a layer (it "
                    "appears in export/import department menus)."),
    "renderable": ("Renderable", "The department's layer composes into the "
                   "render stage. Leave this off for departments that are not "
                   "render layers (tracking, notes, references): the update job "
                   "treats the LAST renderable shot department as the final "
                   "layer to re-import."),
    "independent": ("Independent", "The department does not depend on "
                    "upstream publishes, so a publish upstream of it does not "
                    "propagate into it."),
    "generated": ("Generated", "Produced by Python rather than a Houdini "
                  "workfile: hidden from the Houdini export menus."),
    WORK: ("Work", "How many shots or assets (and Multis) have a workfile or "
           "an export in the department, counted from the project's folders "
           "in the background."),
}


class _WorkSignal(QObject):
    """Carries the background work count back to the editor's thread."""
    done = Signal(int, object)


class _PoolTable(QTableWidget):
    """The pool, a row per department. Dragging a row drops it between two
    others: ``on_move(row, target)`` moves it in the working copy (the
    table is rebuilt from that, rather than letting Qt move cells)."""

    def __init__(self, on_move, parent=None) -> None:
        super().__init__(0, len(COLUMNS), parent)
        self._on_move = on_move
        self.setSelectionBehavior(QAbstractItemView.SelectRows)
        self.setSelectionMode(QAbstractItemView.SingleSelection)
        self.setDragDropMode(QAbstractItemView.InternalMove)
        self.setDragDropOverwriteMode(False)
        self.setDropIndicatorShown(True)
        self.verticalHeader().setVisible(False)

    def drop_row(self, pos) -> int:
        """The row a drop at ``pos`` (viewport coordinates) lands before:
        below a row's middle is after it; below every row is the end."""
        index = self.indexAt(pos)
        if not index.isValid():
            return self.rowCount()
        rect = self.visualRect(index)
        return index.row() + (1 if pos.y() >= rect.center().y() else 0)

    def dropEvent(self, event) -> None:
        if event.source() is not self or self.currentRow() < 0:
            event.ignore()
            return
        row, target = self.currentRow(), self.drop_row(event.position().toPoint())
        # Taken here: Qt moving the cells itself would undo the rebuild.
        event.setDropAction(Qt.IgnoreAction)
        event.accept()
        QTimer.singleShot(0, lambda: self._on_move(row, target))


class DepartmentPoolEditor(QWidget):
    """Edit one project's department pool: order, membership, flags.

    Sits inline on the Projects settings page, under **Project defaults**,
    rather than in a window of its own: the pool is a project default, and a
    button that opened a separate dialog read as one more property of the
    selected project. Changes are held until **Apply**; **Revert** drops
    them.

    A table, a row per department (#122, Remy: "very barebones and doesn't
    allow to add new departments quickly"): the flags tick in place, the
    short label is typed in place, rows drag to a new place (or Move Up /
    Move Down), the Add field takes several names at once
    (``config.department_pool.batch_names``), and the Work column counts
    the shots and assets with work in each department
    (``pipe.department_work``) on a worker thread, so a slow share never
    holds up the page.

    The pool is shared by everyone on the project, so editing can be turned
    off (:meth:`set_project` with ``editable=False``): the table stays
    readable, the controls grey out, and the note says why.
    """

    def __init__(
        self, *, refresh, invalidate_cache, parent=None, count_work=None,
    ) -> None:
        super().__init__(parent)
        self._refresh = refresh
        self._invalidate_cache = invalidate_cache
        # ``count_work(project) -> {context: {department: Work}}``, run off
        # the UI thread; the project's folders by default.
        self._count_work = count_work or _count_work
        self._project = None
        self._editable = False
        self._working: dict[str, list[Entry]] = {c: [] for c in CONTEXTS}
        self._original: dict[str, list[str]] = {c: [] for c in CONTEXTS}
        self._snapshot: dict[str, list[tuple]] = self._state()
        self._context = "shots"
        self._current: int | None = None
        # The work count: None until counted (or when it could not be).
        self._work: dict | None = None
        self._work_failed = False
        self._work_token = 0
        self._work_signal = _WorkSignal(self)
        self._work_signal.done.connect(self._on_work_counted)
        self._build_ui()
        self._refresh_table()

    # ── Project ───────────────────────────────────────

    def set_project(self, project, *, editable: bool, note: str = "") -> None:
        """Show *project*'s pool (``None``: nothing to show, *note* says why).

        *editable* False shows the pool read-only. *note* is the line above
        the controls: why editing is off, or why there is nothing to show.
        """
        self._project = project
        self._editable = editable and project is not None
        self._note.setText(note)
        self._note.setVisible(bool(note))
        self._current = None
        if project is None:
            self._working = {c: [] for c in CONTEXTS}
        else:
            store = project.store()
            self._working = {c: pool_mod.load_entries(store, c) for c in CONTEXTS}
        self._original = {c: [d.name for d in depts]
                          for c, depts in self._working.items()}
        self._snapshot = self._state()
        self._refused.hide()
        self._start_work_count()
        self._refresh_table()

    def dirty(self) -> bool:
        """Whether there are changes Apply has not written yet."""
        return self._state() != self._snapshot

    def _state(self) -> dict[str, list[tuple]]:
        return {c: [tuple(vars(d).values()) for d in depts]
                for c, depts in self._working.items()}

    # ── Work ──────────────────────────────────────────

    def _start_work_count(self) -> None:
        """Count the work in each department on a worker thread; the Work
        column shows "…" until it is in. A newer count (another project, an
        Apply) makes an older one's answer be dropped."""
        self._work_token += 1
        self._work = None
        self._work_failed = False
        if self._project is None:
            return
        token, project, count = self._work_token, self._project, self._count_work
        signal = self._work_signal

        def run() -> None:
            try:
                result = count(project)
            except Exception:
                import logging
                logging.getLogger(__name__).exception(
                    "Counting the work in each department failed")
                result = None
            try:
                signal.done.emit(token, result)
            except RuntimeError:
                pass  # the editor went away first

        threading.Thread(target=run, name="th-bg: department work", daemon=True).start()

    def _on_work_counted(self, token: int, result) -> None:
        if token != self._work_token:
            return
        self._work = result if result is not None else {}
        self._work_failed = result is None
        self._refresh_table()

    def work_counted(self) -> bool:
        """Whether the Work column holds its count (for the harness)."""
        return self._work is not None

    def _work_of(self, name: str):
        from tumblepipe.pipe.department_work import Work
        if self._work is None:
            return None
        return self._work.get(self._context, {}).get(name, Work())

    # ── UI ────────────────────────────────────────────

    def _build_ui(self) -> None:
        outer = QVBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)
        outer.setSpacing(scaled(6))

        hint = QLabel(
            "<b>Order is the pipeline order</b>: later departments layer over "
            "earlier ones in the staged build, and everything below a "
            "department counts as downstream of it. Drag a row to move it; "
            "tick a flag or double-click a short label to change it."
        )
        hint.setWordWrap(True)
        hint.setTextFormat(Qt.RichText)
        hint.setStyleSheet(_HINT)
        outer.addWidget(hint)

        # Why editing is off, or why there is nothing to show.
        self._note = QLabel("")
        self._note.setWordWrap(True)
        self._note.setStyleSheet(
            f'font-family: "{FONT_FAMILY}"; font-size: {FONT_SMALL}px; '
            f"color: {ACCENT}; border: none; background: transparent;"
        )
        self._note.hide()
        outer.addWidget(self._note)

        self._context_combo = QComboBox()
        self._context_combo.addItems(CONTEXTS)
        self._context_combo.setStyleSheet(COMBO_STYLE)
        self._context_combo.setToolTip(
            "Which pool: the shot, asset or render departments.")
        # The artist's choice only: ``currentTextChanged`` also fires with ''
        # as the combo empties when the page is deleted.
        self._context_combo.textActivated.connect(self._on_context_changed)
        outer.addWidget(self._context_combo)

        # Several at once: "track, notes" or one per line.
        add_row = QHBoxLayout()
        add_row.setSpacing(scaled(6))
        self._add_edit = QLineEdit()
        self._add_edit.setPlaceholderText(
            "New departments, e.g. track, notes (commas or spaces between)")
        self._add_edit.setToolTip(
            "Type one or more department names and press Add (or Enter). They "
            "go in after the selected department, or at the end, publishable "
            "and enabled. Names already in the pool, reserved names and "
            "Windows device names are left out, saying why.")
        self._add_edit.returnPressed.connect(self._on_add)
        add_row.addWidget(self._add_edit, stretch=1)
        self._add_btn = QPushButton("Add")
        self._add_btn.setStyleSheet(GHOST_STYLE)
        self._add_btn.clicked.connect(self._on_add)
        add_row.addWidget(self._add_btn)
        outer.addLayout(add_row)
        self._refused = QLabel("")
        self._refused.setWordWrap(True)
        self._refused.setStyleSheet(_HINT)
        self._refused.hide()
        outer.addWidget(self._refused)

        row = QHBoxLayout()
        row.setSpacing(scaled(6))
        self._table = _PoolTable(self._move_to, self)
        self._table.setStyleSheet(TABLE_STYLE)
        self._table.setMinimumHeight(scaled(200))
        for column, name in enumerate(COLUMNS):
            label, tip = _HEADERS[name]
            item = QTableWidgetItem(label)
            item.setToolTip(tip)
            self._table.setHorizontalHeaderItem(column, item)
        header = self._table.horizontalHeader()
        header.setSectionResizeMode(QHeaderView.ResizeToContents)
        header.setSectionResizeMode(COLUMNS.index(NAME), QHeaderView.Stretch)
        self._table.itemChanged.connect(self._on_item_changed)
        self._table.currentCellChanged.connect(
            lambda r, _c, _pr, _pc: self._on_row_changed(r))
        row.addWidget(self._table, stretch=1)

        buttons = QVBoxLayout()
        buttons.setSpacing(scaled(4))
        self._edit_buttons: list[QPushButton] = [self._add_btn]
        for label, slot in (
            ("Remove", self._on_remove),
            ("Move Up", self._on_move_up),
            ("Move Down", self._on_move_down),
        ):
            btn = QPushButton(label)
            btn.setStyleSheet(GHOST_STYLE)
            btn.clicked.connect(slot)
            buttons.addWidget(btn)
            self._edit_buttons.append(btn)
        buttons.addStretch()
        row.addLayout(buttons)
        outer.addLayout(row)

        footer = QHBoxLayout()
        footer.addStretch()
        self._revert_btn = QPushButton("Revert")
        self._revert_btn.setStyleSheet(GHOST_STYLE)
        self._revert_btn.setToolTip(
            "Drop the changes made here since the last Apply.")
        self._revert_btn.clicked.connect(self._on_revert)
        footer.addWidget(self._revert_btn)
        self._apply_btn = QPushButton("Apply Department Changes")
        self._apply_btn.setStyleSheet(_PRIMARY)
        self._apply_btn.clicked.connect(self._on_apply)
        footer.addWidget(self._apply_btn)
        outer.addLayout(footer)

    # ── Table ─────────────────────────────────────────

    def _depts(self) -> list[Entry]:
        return self._working[self._context]

    def _refresh_table(self) -> None:
        """Rebuild the rows from the working copy, keeping the selection
        and the scroll (#35: a Move Down near the bottom of a long pool
        jumped the list back to the top)."""
        table = self._table
        scroll = table.verticalScrollBar().value()
        table.blockSignals(True)
        table.setRowCount(0)
        depts = self._depts()
        table.setRowCount(len(depts))
        for row, dept in enumerate(depts):
            for column, name in enumerate(COLUMNS):
                table.setItem(row, column, self._item(dept, name))
        table.setColumnHidden(COLUMNS.index(WORK), self._context not in WORK_CONTEXTS)
        table.setDragEnabled(self._editable)
        table.setAcceptDrops(self._editable)
        table.viewport().setAcceptDrops(self._editable)
        table.blockSignals(False)
        table.verticalScrollBar().setValue(scroll)
        if self._current is not None and 0 <= self._current < len(depts):
            table.setCurrentCell(self._current, 0)
            table.scrollToItem(table.item(self._current, 0))
        else:
            self._current = None
            table.clearSelection()
        self._update_enabled()

    def _item(self, dept: Entry, column: str) -> QTableWidgetItem:
        base = Qt.ItemIsSelectable | Qt.ItemIsEnabled
        if self._editable:
            # Drop-enabled too: Qt refuses a drag let go over a row that is
            # not (the table places it, before or after that row).
            base |= Qt.ItemIsDragEnabled | Qt.ItemIsDropEnabled
        if column == NAME:
            item = QTableWidgetItem(dept.name)
            item.setFlags(base)
            tips = []
            if dept.is_new:
                tips.append("New: added to the pool on Apply.")
                font = QFont(item.font())
                font.setItalic(True)
                item.setFont(font)
            if not dept.enabled:
                tips.append("Retired (Enabled is off): hidden from every menu, "
                            "its files kept.")
            item.setToolTip(" ".join(tips))
        elif column == SHORT:
            item = QTableWidgetItem(dept.short)
            item.setFlags(base | (Qt.ItemIsEditable if self._editable else Qt.NoItemFlags))
            item.setToolTip(_HEADERS[SHORT][1])
        elif column == WORK:
            from tumblepipe.pipe.department_work import work_text
            work = self._work_of(dept.name)
            if dept.is_new:
                text, tip = "", "New: no work yet."
            elif self._work_failed:
                text, tip = "", "The work could not be counted; see the log."
            else:
                text = work_text(work, self._context, counted=self._work is not None)
                tip = _HEADERS[WORK][1]
            item = QTableWidgetItem(text)
            item.setFlags(base)
            item.setToolTip(tip)
        else:
            item = QTableWidgetItem("")
            item.setFlags(base | (Qt.ItemIsUserCheckable if self._editable else Qt.NoItemFlags))
            item.setCheckState(Qt.Checked if getattr(dept, column) else Qt.Unchecked)
            item.setToolTip(_HEADERS[column][1])
        if not dept.enabled:
            item.setForeground(QColor(TEXT_DIM))
        return item

    def _update_enabled(self) -> None:
        """Grey out what cannot be used: all but the table when read-only."""
        has_project = self._project is not None
        self._context_combo.setEnabled(has_project)
        self._table.setEnabled(has_project)
        self._add_edit.setEnabled(self._editable)
        for btn in self._edit_buttons:
            btn.setEnabled(self._editable)
        dirty = self._editable and self.dirty()
        self._apply_btn.setEnabled(dirty)
        self._revert_btn.setEnabled(dirty)

    def _on_context_changed(self, context: str) -> None:
        if context == self._context:
            return
        self._context = context
        self._current = None
        self._refused.hide()
        self._refresh_table()

    def _on_row_changed(self, row: int) -> None:
        self._current = row if 0 <= row < len(self._depts()) else None

    def _on_item_changed(self, item: QTableWidgetItem) -> None:
        """A flag ticked or a short label typed: into the working copy."""
        if not self._editable:
            return
        row, column = item.row(), COLUMNS[item.column()]
        depts = self._depts()
        if not 0 <= row < len(depts):
            return
        dept = depts[row]
        if column == SHORT:
            dept.short = item.text().strip()
        elif column in FLAG_COLUMNS:
            setattr(dept, column, item.checkState() == Qt.Checked)
        else:
            return
        self._current = row
        # Rebuilt after this signal returns: a retired row greys at once.
        QTimer.singleShot(0, self._refresh_table)
        self._update_enabled()

    def set_flag(self, name: str, flag: str, value) -> None:
        """Tick (or type) ``flag`` of department ``name`` in this context's
        table, as a click would."""
        row = [d.name for d in self._depts()].index(name)
        item = self._table.item(row, COLUMNS.index(flag))
        if flag == SHORT:
            item.setText(value)
        else:
            item.setCheckState(Qt.Checked if value else Qt.Unchecked)

    # ── Buttons ───────────────────────────────────────

    def add_names(self, text: str) -> list[str]:
        """Add the departments named in ``text`` after the selection (or
        at the end); the names added. Refused names stay in the field, and
        the line under it says why."""
        added, refused = pool_mod.batch_names(text, [d.name for d in self._depts()])
        if added:
            entries, rows = pool_mod.insert_entries(self._depts(), added, self._current)
            self._working[self._context] = entries
            self._current = rows[-1]
        self._add_edit.setText(" ".join(name for name, _why in refused))
        if refused:
            self._refused.setText("Not added: " + "; ".join(why for _n, why in refused) + ".")
        self._refused.setVisible(bool(refused))
        self._refresh_table()
        return added

    def _on_add(self) -> None:
        if self._editable and self._add_edit.text().strip():
            self.add_names(self._add_edit.text())

    def _on_remove(self) -> None:
        if self._current is None:
            return
        dept = self._depts()[self._current]
        work = None if dept.is_new else self._work_of(dept.name)
        from tumblepipe.pipe.department_work import work_text
        held = work_text(work, self._context) if work is not None else ""
        has = (f"It has work on {held}: those workfiles and exports stay on "
               "disk. " if held and held != "none" else
               "Its workfiles and exports stay on disk. ")
        answer = QMessageBox.question(
            self, "Remove Department",
            f"Remove '{dept.name}' from the {self._context} pool?\n\n"
            + has + "This only takes it out of the pool. Entities scoped to "
            "it will quietly drop it.\n\n"
            "To retire a department without losing it from the pool, untick "
            "Enabled instead.",
        )
        if answer != QMessageBox.Yes:
            return
        del self._depts()[self._current]
        self._current = None
        self._refresh_table()

    def _move_to(self, row: int, target: int) -> None:
        """Move row ``row`` to before row ``target`` (a drag, or the
        buttons)."""
        if not self._editable or not 0 <= row < len(self._depts()):
            return
        entries, landed = pool_mod.move_entry(self._depts(), row, target)
        self._working[self._context] = entries
        self._current = landed
        self._refresh_table()

    def _on_move_up(self) -> None:
        if self._current is not None and self._current > 0:
            self._move_to(self._current, self._current - 1)

    def _on_move_down(self) -> None:
        if self._current is not None and self._current + 1 < len(self._depts()):
            self._move_to(self._current, self._current + 2)

    # ── Commit ────────────────────────────────────────

    def _order_changed(self) -> bool:
        """Did an *existing* department move relative to the others?

        Adding a new department, anywhere, is not a reorder: nothing that
        already exists changed position, so it must not raise the warning.
        """
        return any(
            pool_mod.order_changed(self._original[c], self._working[c])
            for c in CONTEXTS
        )

    def _trailing_renderable_warning(self) -> str | None:
        """A new renderable department appended last to the shots pool.

        The update job re-imports the LAST renderable shot department as "the"
        final layer, so a tracking-style department tacked on the end with
        renderable ticked silently hijacks it.
        """
        depts = [d for d in self._working["shots"] if d.enabled]
        renderable = [d for d in depts if d.renderable]
        if not renderable:
            return None
        last = renderable[-1]
        if not last.is_new:
            return None
        return (
            f"'{last.name}' is the last renderable shot department, which "
            "makes it the final layer the update job re-imports. If it is not "
            "actually a render layer, untick Renderable."
        )

    def _on_apply(self) -> None:
        warnings: list[str] = []
        if self._order_changed():
            warnings.append(
                "You reordered the pool. Order is the pipeline order: this "
                "changes USD sublayer strength and what counts as downstream "
                "for every existing shot and asset in this project."
            )
        trailing = self._trailing_renderable_warning()
        if trailing:
            warnings.append(trailing)

        if warnings:
            answer = QMessageBox.warning(
                self, "Apply Department Changes",
                "\n\n".join(warnings) + "\n\nApply anyway?",
                QMessageBox.Yes | QMessageBox.No,
                QMessageBox.No,
            )
            if answer != QMessageBox.Yes:
                return

        try:
            self._commit()
        except Exception as exc:
            report_failure("Applying the department changes", exc)
            return

        self._invalidate_cache()
        self._refresh.detail()
        # Re-read what was written, so the editor shows the pool as it now is
        # and Apply greys out until the next change. Keep the department
        # that was selected: dropping it made the next Move Down after an
        # Apply silently do nothing (#35).
        selected = (self._depts()[self._current].name
                    if self._current is not None else None)
        self.set_project(self._project, editable=self._editable,
                         note=self._note.text())
        names = [d.name for d in self._depts()]
        if selected in names:
            self._current = names.index(selected)
            self._refresh_table()

    def _on_revert(self) -> None:
        self.set_project(self._project, editable=self._editable,
                         note=self._note.text())

    def _commit(self) -> None:
        from tumblepipe.config import department as dept_mod

        store = self._project.store()
        for context in CONTEXTS:
            live = dept_mod.list_departments_in(store, context, include_disabled=True)
            pool_mod.apply_operations(
                store, context, pool_mod.operations(live, self._working[context]))


def _count_work(project) -> dict:
    """``{context: {department: Work}}`` from the project's folders."""
    from tumblepipe.pipe.department_work import department_work, project_storage
    storage = project_storage(project)
    return {context: department_work(storage, context) for context in WORK_CONTEXTS}


class EntityDepartmentsDialog(QDialog):
    """Choose which departments one shot or asset uses.

    Apply stores what the Entity Editor's Departments column stores (#121,
    ``config.department.departments_to_write``): an entity ticked as it
    inherits, storing nothing of its own, stores nothing, so it keeps
    following its category or sequence; otherwise everything ticked stores
    an EMPTY assignment, the whole pool (a department added to the pool
    later reaches it), even where its category scopes it. **Inherit** drops
    its own assignment, so it follows its category or sequence again.
    Unticking is a scoping decision and nothing more: the workfiles and
    exports of an unticked department stay on disk and keep composing into
    the staged build, and the browser goes on showing them, flagged.
    Nothing here can change a render.
    """

    def __init__(
        self, asset_id: str, *, resolver, index, refresh,
        invalidate_cache, parent=None,
    ) -> None:
        super().__init__(parent)
        self._refresh = refresh
        self._invalidate_cache = invalidate_cache
        self._asset_id = asset_id

        project = resolver.project_for(asset_id)
        self._entity_uri = resolver.uri_for(asset_id)
        if project is None or self._entity_uri is None:
            raise ValueError(f"Not a pipeline entity: {asset_id}")
        self._project = project

        from tumblepipe.config.department import (
            departments_source_text, entity_departments_source_in,
            entity_kind, get_entity_departments_in,
            inherited_entity_departments_in, list_department_names_in,
            list_departments_in, own_entity_departments_in,
        )
        store = project.store()
        self._context = self._entity_uri.segments[0]
        self._pool = [
            d.name for d in
            list_departments_in(store, self._context, include_generated=False)
        ]
        # Every name the store takes (disabled and generated ones too).
        self._known = set(list_department_names_in(store, self._context))
        assigned = get_entity_departments_in(store, self._entity_uri)
        self._own = own_entity_departments_in(store, self._entity_uri)
        self._inherited = inherited_entity_departments_in(store, self._entity_uri)
        # Where the ticks come from (Remy, 2026-11-30: "it says it's
        # inheriting but I don't know where from").
        self._source_text = departments_source_text(
            self._entity_uri,
            entity_departments_source_in(store, self._entity_uri),
        )
        if self._own == [] and self._inherited:
            # Its own [] hides a scoped category: say it is its own choice.
            self._source_text = (
                f"Chosen on this {entity_kind(self._entity_uri)}: every "
                "department, including the ones its parent leaves out."
            )
        # No assignment means "inherit the pool" — show that as everything
        # ticked, which is also how the user turns it back off.
        self._checked = set(assigned) if assigned else set(self._pool)
        self._with_work = set(
            index.department_versions(asset_id).keys()
        )

        self.setWindowTitle(f"Departments — {asset_id.split('/')[-1]}")
        self._build_ui()

    def _build_ui(self) -> None:
        outer = QVBoxLayout(self)
        outer.setSpacing(scaled(6))

        hint = QLabel(
            "The departments this entity uses. Unticking one only hides it "
            "from menus and task lists — any workfile or export it already "
            "has stays on disk, keeps rendering, and keeps showing here."
        )
        hint.setWordWrap(True)
        hint.setStyleSheet(
            f'font-family: "{FONT_FAMILY}"; font-size: {FONT_SMALL}px; '
            f"color: {TEXT_DIM}; border: none; background: transparent;"
        )
        outer.addWidget(hint)

        source = QLabel(self._source_text)
        source.setWordWrap(True)
        source.setStyleSheet(hint.styleSheet())
        outer.addWidget(source)

        self._boxes: list[QCheckBox] = []
        for name in self._pool:
            cb = QCheckBox(name)
            cb.setChecked(name in self._checked)
            if name in self._with_work:
                cb.setToolTip(
                    f"{name} has a workfile. Unticking it will not touch it."
                )
            outer.addWidget(cb)
            self._boxes.append(cb)

        footer = QHBoxLayout()
        all_btn = QPushButton("Use all")
        all_btn.setStyleSheet(BUTTON_GHOST_STYLE)
        all_btn.setToolTip(
            "Tick every department. Applied, this entity follows the "
            f"project's whole {self._context} pool, including departments "
            "added to it later."
        )
        all_btn.clicked.connect(self._on_use_all)
        footer.addWidget(all_btn)
        inherited = ", ".join(self._inherited) or "every department"
        self._inherit_btn = QPushButton("Inherit")
        self._inherit_btn.setStyleSheet(BUTTON_GHOST_STYLE)
        self._inherit_btn.setToolTip(
            "Drop this entity's own choice, so it follows its category or "
            f"sequence again: {inherited}."
        )
        self._inherit_btn.clicked.connect(self._on_inherit)
        # Only an entity with its own choice has something to drop.
        self._inherit_btn.setVisible(self._own is not None)
        footer.addWidget(self._inherit_btn)
        footer.addStretch()
        cancel = QPushButton("Cancel")
        cancel.setStyleSheet(BUTTON_GHOST_STYLE)
        cancel.clicked.connect(self.reject)
        footer.addWidget(cancel)
        apply_btn = QPushButton("Apply")
        apply_btn.setStyleSheet(BUTTON_PRIMARY_STYLE)
        apply_btn.clicked.connect(self._on_apply)
        footer.addWidget(apply_btn)
        outer.addLayout(footer)

    def _on_use_all(self) -> None:
        for cb in self._boxes:
            cb.setChecked(True)

    def _on_apply(self) -> None:
        selected = [cb.text() for cb in self._boxes if cb.isChecked()]
        if not selected:
            QMessageBox.warning(
                self, "Departments",
                "An entity needs at least one department. To hide a "
                "department from every entity, retire it in the project's "
                "department pool instead.",
            )
            return

        from tumblepipe.config.department import (
            departments_to_write, set_entity_departments_in,
        )
        # The Entity Editor's rule (#121): ticked as it inherits, an entity
        # storing nothing stores nothing; everything ticked is [] (the
        # whole pool, departments added later included).
        names = departments_to_write(
            self._pool, selected, self._inherited, self._own)
        if names is None:
            self.accept()
            return
        try:
            set_entity_departments_in(
                self._project.store(), self._entity_uri,
                [n for n in names if n in self._known])
        except Exception as exc:
            report_failure(f"Setting the departments of {self._entity_uri}", exc)
            return
        self._written()

    def _on_inherit(self) -> None:
        from tumblepipe.config.department import clear_entity_departments_in
        try:
            clear_entity_departments_in(self._project.store(), self._entity_uri)
        except Exception as exc:
            report_failure(f"Resetting the departments of {self._entity_uri}", exc)
            return
        self._written()

    def _written(self) -> None:
        self._invalidate_cache()
        self._refresh.card(self._asset_id)
        self._refresh.detail()
        self.accept()
