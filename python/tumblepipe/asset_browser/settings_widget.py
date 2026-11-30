"""Pipeline catalog settings widget — the Projects page.

Three sections, split by who a change reaches:

* **Your projects** — which projects this artist's asset browser lists.
  Per artist (``projects.json``); nothing here touches a project's files.
  The project TumbleTrove Desktop launched is locked: Desktop rewrites its
  paths on every launch, so editing them here only looked like it worked.
* **Behaviour** — this artist's toggles, saved as they are clicked.
* **Project defaults** — the selected project's own configuration, shared
  by everyone on it: today the department pool. Editing it needs an
  organisation admin (:mod:`.access`); everyone else sees it read-only.

Lives in its own module so the import cost (PySide6 widgets) is paid
only when the user opens the gear-icon settings dialog.
"""

from __future__ import annotations

from pathlib import Path

from PySide6.QtWidgets import (
    QCheckBox, QFileDialog, QFormLayout, QHBoxLayout, QLabel,
    QLineEdit, QListWidget, QListWidgetItem, QMessageBox, QPushButton,
    QVBoxLayout, QWidget,
)

from .projects import ProjectConfig
from tumbletrove.asset_browser.core.theme import (
    ACCENT, BUTTON_PRIMARY_STYLE, FONT_FAMILY, FONT_SMALL,
    TEXT_DIM, TEXT_PRIMARY, scaled,
)
from tumbletrove.settings.widgets import section_header

from tumblepipe.pipe.houdini.ui.report import report_failure

from . import access
from .libraries import (
    ENV_VAR, LIBRARY_FILE, LibraryError, read_library, write_library_file,
)
from .departments import GHOST_STYLE, LIST_STYLE, DepartmentPoolEditor


#: (bucket word, plural) per flat kind: also the ``kind`` that
#: ``catalog.delete_bucket`` takes.
_BUCKET_WORDS = {"assets": ("category", "categories"),
                 "shots": ("sequence", "sequences")}


def remove_empty_message(kind: str, bucket: str, names: list[str]) -> str:
    """The text of the offer to remove the empty ``names`` once ``kind``
    (``"assets"`` / ``"shots"``) is flat, ``bucket`` its implicit one."""
    word, words = _BUCKET_WORDS[kind]
    entity = "asset" if kind == "assets" else "shot"
    listing = "\n".join(f"  • {name}" for name in names)
    these = (f"This {word} holds" if len(names) == 1
             else f"These {words} hold")
    them = "it" if len(names) == 1 else "them"
    return (
        f"The {entity} list is flat now: new {entity}s go into {bucket}, "
        f"which the browser does not show.\n\n"
        f"{these} no {entity}s and nothing else uses {them}:\n\n"
        f"{listing}\n\n"
        f"Remove {them}? Cancel keeps {them}, hidden while the list is flat; "
        f"turning the flat list off shows {them} again."
    )


def confirm_remove_empty(parent, kind: str, bucket: str,
                         names: list[str]) -> bool:
    """Whether the artist removes the empty ``names`` (Cancel is the
    default button)."""
    from tumbletrove.asset_browser.ui.dialogs import confirm_destructive
    words = _BUCKET_WORDS[kind][1]
    return confirm_destructive(
        parent, title=f"Remove empty {words}",
        message=remove_empty_message(kind, bucket, names),
        action_label="Remove",
    )


def _small_label(text: str, color: str) -> QLabel:
    label = QLabel(text)
    label.setWordWrap(True)
    label.setStyleSheet(
        f'font-family: "{FONT_FAMILY}"; font-size: {FONT_SMALL}px; '
        f"color: {color}; border: none; background: transparent;"
    )
    return label


class PipelineSettingsWidget(QWidget):
    """Project list + edit form + Apply for the Pipeline catalog."""

    def __init__(self, catalog, parent=None) -> None:
        super().__init__(parent)
        self._catalog = catalog
        # Working copy of the registry — committed on Apply.
        self._working: list[ProjectConfig] = [
            ProjectConfig(
                name=p.name,
                project_path=p.project_path,
                pipeline_path="",
                config_path=p.config_path,
                library_paths=list(p.library_paths),
            )
            for p in catalog._registry.all()
        ]
        self._current_index: int | None = None
        self._build_ui()
        if self._working:
            self._list.setCurrentRow(0)

    # ── UI construction ───────────────────────────────

    def _build_ui(self) -> None:
        outer = QVBoxLayout(self)
        outer.setContentsMargins(0, 0, 0, 0)
        outer.setSpacing(scaled(6))

        outer.addWidget(section_header(
            "Your projects",
            "The projects your asset browser lists, merged into one grid. "
            "These are yours alone: changing them never touches a project's "
            "files or anyone else's setup.",
            self,
        ))

        # ── Project list + add/remove buttons row ──
        list_row = QHBoxLayout()
        list_row.setContentsMargins(0, 0, 0, 0)
        list_row.setSpacing(scaled(6))

        self._list = QListWidget(self)
        self._list.setStyleSheet(LIST_STYLE)
        self._list.setMinimumHeight(scaled(90))
        self._list.currentRowChanged.connect(self._on_row_changed)
        list_row.addWidget(self._list, stretch=1)

        btn_col = QVBoxLayout()
        btn_col.setContentsMargins(0, 0, 0, 0)
        btn_col.setSpacing(scaled(4))

        self._add_btn = QPushButton("Add")
        self._add_btn.setStyleSheet(GHOST_STYLE)
        self._add_btn.clicked.connect(self._on_add)
        btn_col.addWidget(self._add_btn)

        self._remove_btn = QPushButton("Remove")
        self._remove_btn.setStyleSheet(GHOST_STYLE)
        self._remove_btn.clicked.connect(self._on_remove)
        btn_col.addWidget(self._remove_btn)

        btn_col.addStretch()
        list_row.addLayout(btn_col)
        outer.addLayout(list_row)

        # ── Edit form for the selected project ──
        self._form_holder = QWidget(self)
        form = QFormLayout(self._form_holder)
        form.setContentsMargins(0, scaled(4), 0, scaled(4))

        self._name_edit = QLineEdit()
        self._name_edit.setPlaceholderText("e.g. RND or growth")
        self._name_edit.editingFinished.connect(self._sync_from_form)
        form.addRow("Name", self._name_edit)

        # Project path with browse button
        proj_row = QHBoxLayout()
        proj_row.setContentsMargins(0, 0, 0, 0)
        proj_row.setSpacing(scaled(4))
        self._project_edit = QLineEdit()
        self._project_edit.setPlaceholderText("P:/RND")
        self._project_edit.editingFinished.connect(self._sync_from_form)
        proj_row.addWidget(self._project_edit, stretch=1)
        self._browse_btn = QPushButton("Browse…")
        self._browse_btn.setStyleSheet(GHOST_STYLE)
        self._browse_btn.clicked.connect(self._on_browse)
        proj_row.addWidget(self._browse_btn)
        form.addRow("Project Path", proj_row)

        self._config_edit = QLineEdit()
        self._config_edit.setPlaceholderText("(optional)")
        self._config_edit.editingFinished.connect(self._sync_from_form)
        form.addRow("Config Path", self._config_edit)

        outer.addWidget(self._form_holder)

        # ── Libraries of the selected project ──
        # Editable for the launched project too: Desktop sets its paths,
        # not these. Its TH_LIBRARY_PATH rows are shown locked.
        lib_row = QHBoxLayout()
        lib_row.setContentsMargins(0, 0, 0, 0)
        lib_row.setSpacing(scaled(6))
        self._lib_list = QListWidget(self)
        self._lib_list.setStyleSheet(LIST_STYLE)
        self._lib_list.setMinimumHeight(scaled(60))
        self._lib_list.currentRowChanged.connect(self._update_library_buttons)
        lib_row.addWidget(self._lib_list, stretch=1)
        lib_btns = QVBoxLayout()
        lib_btns.setContentsMargins(0, 0, 0, 0)
        lib_btns.setSpacing(scaled(4))
        self._lib_add_btn = QPushButton("Add…")
        self._lib_add_btn.setStyleSheet(GHOST_STYLE)
        self._lib_add_btn.clicked.connect(self._on_add_library)
        lib_btns.addWidget(self._lib_add_btn)
        self._lib_remove_btn = QPushButton("Remove")
        self._lib_remove_btn.setStyleSheet(GHOST_STYLE)
        self._lib_remove_btn.clicked.connect(self._on_remove_library)
        lib_btns.addWidget(self._lib_remove_btn)
        lib_btns.addStretch()
        lib_row.addLayout(lib_btns)
        lib_holder = QWidget(self)
        lib_form = QFormLayout(lib_holder)
        lib_form.setContentsMargins(0, 0, 0, scaled(4))
        lib_form.addRow("Libraries", lib_row)
        outer.addWidget(lib_holder)
        outer.addWidget(_small_label(
            "Folders outside the project whose recipes and texture sets "
            "this project uses. Projects listing the same folder share it. "
            f"Rows marked {ENV_VAR} come from the project's launch "
            "environment (TumbleTrove Desktop) and are changed there.",
            TEXT_DIM))

        # Why the launched project's fields are locked.
        self._lock_note = _small_label("", ACCENT)
        self._lock_note.hide()
        outer.addWidget(self._lock_note)

        # ── Apply button (commits to disk + reinits clients) ──
        apply_row = QHBoxLayout()
        apply_row.setContentsMargins(0, 0, 0, 0)
        apply_row.addStretch()
        self._apply_btn = QPushButton("Apply Project Changes")
        self._apply_btn.setStyleSheet(BUTTON_PRIMARY_STYLE)
        self._apply_btn.clicked.connect(self._on_apply)
        apply_row.addWidget(self._apply_btn)
        outer.addLayout(apply_row)

        # ── Behaviour toggles ──
        outer.addWidget(section_header(
            "Behaviour", "Yours alone, saved as you click.", self))

        self._autosave_checkbox = QCheckBox(
            "Autosave (version up) on scene change"
        )
        self._autosave_checkbox.setToolTip(
            "When opening a different workfile from the asset browser and "
            "the current scene has unsaved changes:\n"
            "  • On — version-up-save it silently, no prompt.\n"
            "  • Off — ask first; choosing Save still writes a NEW version "
            "(it never overwrites the current workfile in place).\n"
            "The current scene must have a pipeline context (an entity URI "
            "/ department / version); off-pipeline hips fall back to "
            "Houdini's native prompt.\n"
            "The Alt+D department jump follows this too (its Autosave slot "
            "switches it); off, the jump shows Houdini's own prompt."
        )
        self._autosave_checkbox.setChecked(
            self._catalog._prefs.autosave_on_scene_change
        )
        self._autosave_checkbox.toggled.connect(self._on_autosave_toggled)
        outer.addWidget(self._autosave_checkbox)

        self._auto_refresh_checkbox = QCheckBox(
            "Auto-import latest on workfile open"
        )
        self._auto_refresh_checkbox.setToolTip(
            "Whenever a scene is opened in this Houdini, from the asset "
            "browser, File > Open or anywhere else, re-execute every "
            "import node in it so 'current' and 'latest' pull in the "
            "newest published versions. Runs in manual update mode and "
            "does not re-cook create_model, so it re-resolves "
            "references without cooking the whole workgraph."
        )
        self._auto_refresh_checkbox.setChecked(
            self._catalog._prefs.auto_refresh_on_open
        )
        self._auto_refresh_checkbox.toggled.connect(
            self._on_auto_refresh_toggled
        )
        outer.addWidget(self._auto_refresh_checkbox)

        self._note_checkbox = QCheckBox("Ask for a version note on save")
        self._note_checkbox.setToolTip(
            "When saving a new workfile version from the asset browser, ask "
            "what changed and store it with the version — it shows in the "
            "browser's Note column.\n"
            "  • On — prompt on every Save. The note is optional; Cancel "
            "aborts the save without burning a version.\n"
            "  • Off — save straight away with a blank note.\n"
            "Saves you did not ask for never prompt either way: the "
            "autosave-on-scene-change path and the crash-time emergency "
            "save always go through silently."
        )
        self._note_checkbox.setChecked(
            self._catalog._prefs.prompt_note_on_save
        )
        self._note_checkbox.toggled.connect(self._on_prompt_note_toggled)
        outer.addWidget(self._note_checkbox)

        self._slate_checkbox = QCheckBox("Show the shot in the camera view")
        self._slate_checkbox.setToolTip(
            "Looking through a camera in a shot's or a Multi's workfile, a "
            "small chip under the frame says which shot it is and where the "
            "playhead is in it (43/96); amber in the pre / post roll, red "
            "outside the shot.\n"
            "On the chip: [-] / [+] make it smaller or bigger, [x] tucks it "
            "into a dot (click the dot to bring it back)."
        )
        self._slate_checkbox.setChecked(self._catalog._prefs.shot_slate)
        self._slate_checkbox.toggled.connect(self._on_shot_slate_toggled)
        outer.addWidget(self._slate_checkbox)

        self._hide_unused_checkbox = QCheckBox(
            "Hide departments with no workfile"
        )
        self._hide_unused_checkbox.setToolTip(
            "On an asset, shot or Multi card, its deck and its hover show "
            "only the departments that have a workfile (or a Multi's "
            "workfile covering them).\n"
            "The detail panel still lists every department, so a first "
            "workfile can be started there."
        )
        self._hide_unused_checkbox.setChecked(
            self._catalog._prefs.hide_unused_departments
        )
        self._hide_unused_checkbox.toggled.connect(
            self._on_hide_unused_toggled
        )
        outer.addWidget(self._hide_unused_checkbox)

        self._preview_notify_checkbox = QCheckBox(
            "Notify when preview frames are ready"
        )
        self._preview_notify_checkbox.setToolTip(
            "When a render or comp submitted to This machine has rendered "
            "its preview frames, show a desktop notification with the shot, "
            "department, version and folder, so a mistake is caught before "
            "the full range renders. The Farm Manager shows a notice either "
            "way. Farm (Deadline) jobs still post to Discord only."
        )
        self._preview_notify_checkbox.setChecked(
            self._catalog._prefs.notify_preview_ready
        )
        self._preview_notify_checkbox.toggled.connect(
            self._on_preview_notify_toggled
        )
        outer.addWidget(self._preview_notify_checkbox)

        # ── Project defaults: the selected project's shared configuration ──
        outer.addWidget(section_header(
            "Project defaults",
            "The selected project's own settings, shared by everyone working "
            "on it.",
            self,
        ))
        self._defaults_title = QLabel("")
        self._defaults_title.setStyleSheet(
            f'font-family: "{FONT_FAMILY}"; font-weight: bold; '
            f"color: {TEXT_PRIMARY}; border: none; background: transparent;"
        )
        outer.addWidget(self._defaults_title)
        outer.addWidget(_small_label(
            "The departments shots and assets can use in this project. This "
            "sets up the pool; which departments a particular shot or asset "
            "uses is chosen on its card, under Departments…, or for assets "
            "in the Entity Editor's Departments column.",
            TEXT_DIM,
        ))
        self._pool_editor = DepartmentPoolEditor(
            refresh=self._catalog._refresh,
            invalidate_cache=self._catalog.invalidate_cache,
            parent=self,
        )
        outer.addWidget(self._pool_editor)

        self._layout_animate_checkbox = QCheckBox("Layout in Animate (Beta)")
        self._layout_animate_checkbox.setToolTip(
            "Layout animates the shot on the USD stage in an APEX Animate "
            "LOP: a control per component, characters on their rigs and a "
            "camera rig. Its publish carries a baked layer for every "
            "department and its keys, which animation copies per character.\n"
            "Off, layout and animation work as they always have. The APEX "
            "LOPs this builds on are Beta in Houdini 22.0."
        )
        self._layout_animate_checkbox.toggled.connect(
            self._on_layout_animate_toggled
        )
        outer.addWidget(self._layout_animate_checkbox)

        # Flat asset / shot lists (config.flat_entities): a tiny project
        # without CHAR / PROP / SET or sequences.
        self._flat_checkboxes = {}
        for kind, label, tip in (
            ("assets", "Flat asset list (no categories)",
             "New assets all go into one category the browser does not "
             "show: no category rows in the sidebar, no Category in New "
             "Asset. Existing categories and their assets stay where they "
             "are; turning this off shows the categories again.\n"
             "Turning it on offers to remove the categories that are "
             "still empty (a new project's CHAR, PROP and SET), and asks "
             "first."),
            ("shots", "Flat shot list (no sequences)",
             "New shots all go into one sequence the browser does not "
             "show: no sequence rows in the sidebar, no Sequence in New "
             "Shot. A project that keeps all its shots in one sequence "
             "goes on using it. Turning this off shows the sequences "
             "again.\n"
             "Turning it on offers to remove the sequences that are "
             "still empty, and asks first."),
        ):
            box = QCheckBox(label)
            box.setToolTip(tip)
            box.toggled.connect(
                lambda checked, kind=kind: self._on_flat_toggled(kind, checked)
            )
            outer.addWidget(box)
            self._flat_checkboxes[kind] = box
        self._defaults_project = None

        # Farm pools and priority presets (#34): Farm Submit offers only
        # what the project lists, and the Database Editor was the only way
        # to change it.
        self._farm_title = QLabel("")
        self._farm_title.setStyleSheet(self._defaults_title.styleSheet())
        outer.addWidget(self._farm_title)
        from .farm_defaults import FarmDefaultsEditor
        self._farm_editor = FarmDefaultsEditor(parent=self)
        outer.addWidget(self._farm_editor)

        self._refresh_list()

    def _save_pref(self, what: str, **changes) -> None:
        """Save the named prefs and bring the catalog's copy up to date.

        Only these keys are written, over a fresh read of the file, so a
        toggle here cannot put back what Farm Submit or the shot slate saved
        since this page loaded (:func:`prefs.update_prefs`). The catalog's
        object is updated in place: the scene controller holds the same one.
        On failure the in-memory value still changes, since that is what the
        catalog reads; the report says it will not survive a restart.
        """
        from dataclasses import fields
        from .prefs import update_prefs
        current = self._catalog._prefs
        for name, value in changes.items():
            setattr(current, name, value)
        try:
            saved = update_prefs(**changes)
        except Exception as exc:
            report_failure(what, exc)
            return
        for f in fields(saved):
            setattr(current, f.name, getattr(saved, f.name))

    def _on_autosave_toggled(self, checked: bool) -> None:
        """Persist the autosave-on-scene-change pref immediately on toggle.

        Independent of the "Apply Project Changes" button — the toggle is
        a single boolean, no validation required, and saving on every
        click keeps the in-memory catalog state and the on-disk JSON in
        sync without needing the user to remember to apply.
        """
        self._save_pref("Saving the autosave preference", autosave_on_scene_change=bool(checked))

    def _on_auto_refresh_toggled(self, checked: bool) -> None:
        """Persist the auto-import-on-open pref immediately on toggle.

        Same fire-and-forget pattern as :meth:`_on_autosave_toggled`: a
        lone boolean, no validation, saved on every click so the catalog's
        in-memory pref (read at workfile-open time) and the on-disk JSON
        stay in sync without the Apply button.
        """
        self._save_pref("Saving the auto-import preference", auto_refresh_on_open=bool(checked))

    def _on_hide_unused_toggled(self, checked: bool) -> None:
        """Hide or show departments with no workfile: saved on every click
        like the toggles here, and the cards rebuild at once."""
        self._save_pref("Saving the hide-departments preference", hide_unused_departments=bool(checked))
        self._catalog._refresh.grid()

    def _on_preview_notify_toggled(self, checked: bool) -> None:
        """The preview-frames desktop notification on / off: saved on every
        click; the local runner reads it each time previews are ready."""
        self._save_pref("Saving the preview notification preference", notify_preview_ready=bool(checked))

    def _on_shot_slate_toggled(self, checked: bool) -> None:
        """The shot slate on / off: saved on every click like the toggles
        here, and the running slate follows at once."""
        self._save_pref("Saving the shot slate preference", shot_slate=bool(checked))
        try:
            from tumblepipe.pipe.houdini.ui import shot_slate
            shot_slate.set_enabled(bool(checked), save=False)
        except Exception as exc:
            report_failure("Switching the shot slate", exc)

    def _on_layout_animate_toggled(self, checked: bool) -> None:
        """Layout in Animate on / off for the selected project: written to
        its config at once, like the toggles above, since it is one value.
        The checkbox is only enabled for someone who may edit the project's
        defaults (:meth:`_show_project_defaults`)."""
        project = self._defaults_project
        if project is None:
            return
        from tumblepipe.config import layout_animate
        try:
            layout_animate.set_enabled_in(project.store(), bool(checked))
        except Exception as exc:
            report_failure("Saving Layout in Animate", exc)

    def _on_flat_toggled(self, kind: str, checked: bool) -> None:
        """A flat asset / shot list on or off for the selected project,
        written at once like Layout in Animate; the sidebars and New Asset
        / New Shot follow. Turned on, it then offers to remove the empty
        categories / sequences (:meth:`_offer_remove_empty`)."""
        project = self._defaults_project
        if project is None:
            return
        from tumblepipe.config import flat_entities
        try:
            flat_entities.set_flat_in(project.store(), kind, bool(checked))
        except Exception as exc:
            report_failure("Saving the flat list setting", exc)
            return
        if checked:
            self._offer_remove_empty(project, kind)
        self._catalog.invalidate_cache()
        self._catalog._refresh.sidebar()
        self._catalog._refresh.grid()

    def _offer_remove_empty(self, project, kind: str) -> None:
        """Offer to remove the categories (``kind="assets"``) or sequences
        (``"shots"``) a flat ``project`` leaves empty, listing them; never
        without the artist's OK.

        The flat setting is already saved: the implicit bucket was chosen
        first, so it is never offered. Cancel keeps them all and the list
        stays flat, since flat is what the checkbox asked for and the
        removal is only a tidy-up on top of it; kept ones are hidden while
        the list is flat and show again when it is turned off. Removal goes
        through the browser's own Delete category / sequence
        (``catalog.delete_bucket``), after the list is worked out again
        from the config, so one that gained an asset or a Multi while the
        dialog was open is kept. Nothing is removed by someone who may not
        edit the project's defaults.
        """
        from tumblepipe.config import flat_entities
        allowed, _reason = access.can_edit_project_defaults(project)
        if not allowed:
            return
        store = project.store()
        try:
            names = flat_entities.removable_buckets_in(store, kind)
            bucket = flat_entities.flat_bucket_in(store, kind) or ""
        except Exception as exc:
            report_failure(f"Finding the empty {_BUCKET_WORDS[kind][1]}", exc)
            return
        if not names or not confirm_remove_empty(self, kind, bucket, names):
            return
        try:
            still = set(flat_entities.removable_buckets_in(store, kind))
        except Exception as exc:
            report_failure(f"Finding the empty {_BUCKET_WORDS[kind][1]}", exc)
            return
        word, words = _BUCKET_WORDS[kind]
        problems = []
        for name in names:
            if name not in still:
                problems.append(
                    f"{word.capitalize()} '{name}' was kept: it is no longer "
                    f"empty.")
                continue
            try:
                ok, message = self._catalog.delete_bucket(
                    project.name, word, name)
            except Exception as exc:
                ok, message = False, f"Removing {word} '{name}' failed: {exc}"
            if not ok:
                problems.append(message)
        if problems:
            QMessageBox.warning(
                self, f"Remove empty {words}", "\n".join(problems))

    def _show_layout_animate(self, project, editable: bool) -> None:
        """The Layout in Animate checkbox for ``project`` (None: off and
        disabled), read from that project's own config."""
        self._defaults_project = project if editable else None
        on = False
        if project is not None:
            from tumblepipe.config import layout_animate
            try:
                on = layout_animate.enabled_in(project.store())
            except Exception as exc:
                report_failure("Reading Layout in Animate", exc)
        box = self._layout_animate_checkbox
        box.blockSignals(True)
        box.setChecked(on)
        box.blockSignals(False)
        box.setEnabled(project is not None and editable)
        self._show_flat(project, editable)

    def _show_flat(self, project, editable: bool) -> None:
        """The flat asset / shot list checkboxes for ``project`` (None: off
        and disabled), read from that project's own config."""
        from tumblepipe.config import flat_entities
        for kind, box in self._flat_checkboxes.items():
            on = False
            if project is not None:
                try:
                    on = flat_entities.is_flat_in(project.store(), kind)
                except Exception as exc:
                    report_failure("Reading the flat list setting", exc)
            box.blockSignals(True)
            box.setChecked(on)
            box.blockSignals(False)
            box.setEnabled(project is not None and editable)

    def _on_prompt_note_toggled(self, checked: bool) -> None:
        """Persist the version-note prompt pref immediately on toggle.

        Same fire-and-forget pattern as the two toggles above: one boolean,
        no validation, written on every click so the catalog's in-memory
        pref (read at save time) and the on-disk JSON stay in sync without
        the Apply button.
        """
        self._save_pref("Saving the version-note preference", prompt_note_on_save=bool(checked))

    # ── Helpers ───────────────────────────────────────

    def _refresh_list(self) -> None:
        self._list.blockSignals(True)
        self._list.clear()
        for proj in self._working:
            label = (
                f"{proj.name}    —    {proj.project_path}"
                if proj.project_path else proj.name
            )
            QListWidgetItem(label, self._list)
        self._list.blockSignals(False)
        self._update_form_enabled()

    def _update_form_enabled(self) -> None:
        has_sel = self._current_index is not None
        locked = has_sel and self._is_launched(self._current_index)
        for w in (
            self._name_edit, self._project_edit, self._config_edit,
            self._browse_btn, self._remove_btn,
        ):
            w.setEnabled(has_sel and not locked)
        self._lock_note.setText(
            "TumbleTrove Desktop launched this project and sets its paths on "
            "every launch. Change them in the project's settings in Desktop."
            if locked else "")
        self._lock_note.setVisible(locked)

    def _is_launched(self, index: int) -> bool:
        """Whether entry *index* is the project Desktop launched."""
        launched = access.launched_project_name()
        return bool(launched) and self._working[index].name == launched

    def _show_project_defaults(self) -> None:
        """Point the Project defaults section at the selected project."""
        if self._current_index is None:
            self._defaults_title.setText("No project selected")
            self._pool_editor.set_project(
                None, editable=False, note="Select a project above.")
            self._show_layout_animate(None, False)
            self._farm_title.setText("Farm")
            self._farm_editor.set_project(None, editable=False)
            return
        name = self._working[self._current_index].name
        self._defaults_title.setText(f"Department pool — {name}")
        project = self._catalog._registry.get(name)
        if project is None:
            self._pool_editor.set_project(
                None, editable=False,
                note="Apply this project first: its department pool lives in "
                     "its config, which is read once the project is "
                     "registered.")
            self._show_layout_animate(None, False)
            self._farm_title.setText(f"Farm — {name}")
            self._farm_editor.set_project(None, editable=False)
            return
        allowed, reason = access.can_edit_project_defaults(project)
        self._pool_editor.set_project(project, editable=allowed, note=reason)
        self._show_layout_animate(project, allowed)
        self._farm_title.setText(f"Farm — {name}")
        self._farm_editor.set_project(project, editable=allowed)

    def _on_row_changed(self, row: int) -> None:
        if row < 0 or row >= len(self._working):
            self._current_index = None
            self._name_edit.setText("")
            self._project_edit.setText("")
            self._config_edit.setText("")
            self._update_form_enabled()
            self._show_project_defaults()
            self._refresh_libraries()
            return
        if (self._current_index is not None and row != self._current_index
                and self._pool_editor.dirty()
                and not self._confirm_drop_pool_changes()):
            self._list.blockSignals(True)
            self._list.setCurrentRow(self._current_index)
            self._list.blockSignals(False)
            return
        self._current_index = row
        proj = self._working[row]
        self._name_edit.setText(proj.name)
        self._project_edit.setText(proj.project_path)
        self._config_edit.setText(proj.config_path)
        self._update_form_enabled()
        self._show_project_defaults()
        self._refresh_libraries()

    # ── Libraries ─────────────────────────────────────

    def _refresh_libraries(self) -> None:
        """List the selected project's libraries: its launch environment's
        first (locked), then the ones added here."""
        from PySide6.QtCore import Qt
        self._lib_list.clear()
        if self._current_index is None:
            self._update_library_buttons()
            return
        proj = self._working[self._current_index]
        for path in self._catalog._libraries.env_paths(proj.name):
            item = QListWidgetItem(f"{path}    ({ENV_VAR})", self._lib_list)
            item.setFlags(item.flags() & ~Qt.ItemIsSelectable & ~Qt.ItemIsEnabled)
            item.setData(Qt.UserRole, None)
        for path in proj.library_paths:
            item = QListWidgetItem(path, self._lib_list)
            item.setData(Qt.UserRole, path)
        self._update_library_buttons()

    def _update_library_buttons(self, *_args) -> None:
        from PySide6.QtCore import Qt
        has_project = self._current_index is not None
        item = self._lib_list.currentItem()
        self._lib_add_btn.setEnabled(has_project)
        self._lib_remove_btn.setEnabled(
            has_project and item is not None
            and item.data(Qt.UserRole) is not None)

    def _on_add_library(self) -> None:
        """Browse to a folder and list it; a folder that is not a library
        yet is named first (its ``library.json``)."""
        from PySide6.QtWidgets import QInputDialog
        if self._current_index is None:
            return
        path = QFileDialog.getExistingDirectory(
            self, "Select Library Folder", str(Path.home()))
        if not path:
            return
        path = path.replace("\\", "/")
        if not (Path(path) / LIBRARY_FILE).exists():
            try:
                suggested = read_library(path).name
            except LibraryError:
                suggested = Path(path).name
            name, ok = QInputDialog.getText(
                self, "New Library",
                f"{path} is not a library yet. Name it (letters, digits, "
                "- or _); every project listing it shows it under this name:",
                text=suggested)
            if not ok:
                return
            try:
                write_library_file(path, name.strip())
            except (OSError, ValueError) as exc:
                QMessageBox.warning(self, "New Library", str(exc))
                return
        try:
            read_library(path)
        except LibraryError as exc:
            QMessageBox.warning(self, "Libraries", str(exc))
            return
        proj = self._working[self._current_index]
        if path not in proj.library_paths:
            proj.library_paths.append(path)
        self._refresh_libraries()

    def _on_remove_library(self) -> None:
        from PySide6.QtCore import Qt
        item = self._lib_list.currentItem()
        if self._current_index is None or item is None:
            return
        path = item.data(Qt.UserRole)
        proj = self._working[self._current_index]
        if path in proj.library_paths:
            proj.library_paths.remove(path)
        self._refresh_libraries()

    def _confirm_drop_pool_changes(self) -> bool:
        """Ask before unapplied department changes are dropped."""
        return QMessageBox.question(
            self, "Department Pool",
            "Drop the department changes you have not applied?",
        ) == QMessageBox.Yes

    def _sync_from_form(self) -> None:
        """Push the form fields back into the working copy."""
        if self._current_index is None:
            return
        proj = self._working[self._current_index]
        new_name = self._name_edit.text().strip() or proj.name
        proj_new = ProjectConfig(
            name=new_name,
            project_path=self._project_edit.text().strip(),
            pipeline_path="",
            config_path=self._config_edit.text().strip(),
            library_paths=list(proj.library_paths),
        )
        self._working[self._current_index] = proj_new
        self._refresh_list()
        self._list.blockSignals(True)
        self._list.setCurrentRow(self._current_index)
        self._list.blockSignals(False)

    # ── Button handlers ───────────────────────────────

    def _on_add(self) -> None:
        # Append a fresh empty entry, select it, and let the user fill
        # the form.
        i = 1
        base = "new_project"
        existing = {p.name for p in self._working}
        name = base
        while name in existing:
            i += 1
            name = f"{base}_{i}"
        self._working.append(ProjectConfig(
            name=name, project_path="",
            pipeline_path="", config_path="",
        ))
        # pipeline_path is intentionally always "" — TH_PIPELINE_PATH is
        # set globally by hpm and is not a per-project concern.
        self._refresh_list()
        self._list.setCurrentRow(len(self._working) - 1)

    def _on_remove(self) -> None:
        if self._current_index is None:
            return
        del self._working[self._current_index]
        if self._working:
            self._current_index = min(
                self._current_index, len(self._working) - 1,
            )
        else:
            self._current_index = None
        self._refresh_list()
        if self._working:
            self._list.setCurrentRow(self._current_index or 0)
        else:
            self._on_row_changed(-1)

    def _on_browse(self) -> None:
        if self._current_index is None:
            return
        start = self._project_edit.text().strip() or str(Path.home())
        path = QFileDialog.getExistingDirectory(
            self, "Select Project Folder", start,
        )
        if not path:
            return
        path = path.replace("\\", "/")
        self._project_edit.setText(path)
        # Auto-suggest sibling _config path if the user left it blank.
        proj_root = Path(path)
        if not self._config_edit.text().strip():
            cfg_in_proj = proj_root / "_config"
            if cfg_in_proj.exists():
                self._config_edit.setText(str(cfg_in_proj).replace("\\", "/"))
        # If the user hasn't typed a name yet, default to the leaf folder.
        if not self._name_edit.text().strip():
            self._name_edit.setText(proj_root.name)
        self._sync_from_form()

    def _on_apply(self) -> None:
        # Validate every working entry has at minimum a name + project path.
        bad: list[str] = []
        seen_names: set[str] = set()
        for proj in self._working:
            if not proj.name:
                bad.append("(unnamed entry)")
                continue
            if proj.name in seen_names:
                bad.append(f"duplicate name: {proj.name}")
            seen_names.add(proj.name)
            if not proj.project_path:
                bad.append(f"{proj.name}: missing Project Path")
        if bad:
            QMessageBox.warning(
                self, "Project Settings",
                "Fix these issues before applying:\n  - "
                + "\n  - ".join(bad),
            )
            return
        try:
            self._catalog._apply_project_changes(self._working)
        except Exception as exc:
            report_failure("Applying the project changes", exc)
            return
        # A project added here is registered now, so its department pool
        # can be read: show it instead of "Apply this project first".
        self._show_project_defaults()
        QMessageBox.information(
            self, "Project Settings",
            f"Saved {len(self._working)} project(s). "
            "The asset browser grid will repopulate on the next browse.",
        )
