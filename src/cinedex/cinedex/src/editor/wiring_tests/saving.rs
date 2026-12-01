//! Saving and managing edits, wired (Remy, 2026-12-01; TP #132): the Save
//! dialog names the version it writes, File > Save (Ctrl+S) saves with no
//! dialog, Save As saves into an edit the project has, edits are deleted
//! from the Open dialog, and a Cinedex started with nothing named opens the
//! edit opened or saved last.
//!
//! An editor's saves run in the background (a `Command`, not run here), so
//! the work's answer is handed to the editor as the background would, and
//! the writes themselves are `th_pipe::edit_files`' (tested there).

use th_pipe::edit_files;

use super::super::opening::{Request, read};
use super::*;

/// An editor on a project of its own on disk (edits `edits` made in it,
/// each saved `saves` times), editing the newest version of `open` (None:
/// an untitled cut), its prefs (and `recent_edits`) in the project's
/// temporary folder.
struct OnDisk {
    dir: tempfile::TempDir,
    editor: Editor,
}

fn template_ocio() -> String {
    let template = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/project_template");
    template.join("_config/ocio/tumblehead.ocio").to_string_lossy().replace('\\', "/")
}

fn cut(clips: usize) -> WorkingEdit {
    let mut edit = WorkingEdit::new(24, [16, 9], "01:00:00:00");
    let clips = (0..clips).map(|i| VideoClip::new(i as i64 * 10, 10, 0, Source::Slug { text: format!("s{i}") })).collect();
    edit.video.push(Track { color: None, name: "V1".into(), clips });
    edit
}

impl OnDisk {
    fn new(edits: &[&str], saves: usize, open: Option<&str>) -> Self {
        let (dir, root) = th_pipe::testing::make_project();
        let paths = ProjectPaths { root: root.clone(), pipeline: root.clone(), config: root.join("_config") };
        for name in edits {
            edit_files::create_edit(&paths.open().unwrap(), name).unwrap();
            for _ in 0..saves {
                edit_files::save_working(&paths.open().unwrap(), name, &cut(1), None, "").unwrap();
            }
        }
        let ocio = template_ocio();
        let colour = Colour::open(&ocio).expect("the template's OCIO config");
        let origin = match open {
            Some(name) => {
                let version = edit_files::working_versions(&paths.open().unwrap(), name).unwrap().pop();
                Origin::Working { name: name.into(), version }
            }
            None => Origin::Untitled,
        };
        let layout = dir.path().join("prefs").join("layout.json");
        let editor = Editor::with(paths, ocio, Document::new(cut(1), origin), colour, None, None, Some(layout));
        OnDisk { dir, editor }
    }

    fn project(&self) -> th_pipe::Project {
        self.editor.paths.open().unwrap()
    }

    fn recent(&self) -> PathBuf {
        crate::recent_edits::path(&self.dir.path().join("prefs").join("layout.json"))
    }

    fn send(&mut self, message: Message) -> bool {
        !self.editor.update(message).is_empty()
    }

    /// Make a change to the cut (one more clip).
    fn change(&mut self) {
        let clips = self.editor.doc.edit.video[0].clips.len();
        self.editor.doc.edit = cut(clips + 1);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    /// The Save dialog (File > Save Version…) names the version the save
    /// writes, one past the newest on disk (it said v0001 and wrote
    /// v0002); the window's title keeps naming the version open.
    #[test]
    fn the_save_dialog_names_the_version_written(saves in 1usize..5) {
        let mut disk = OnDisk::new(&["Master"], saves, Some("Master"));
        let open = format!("v{saves:04}");
        prop_assert_eq!(disk.editor.doc.title(), format!("Master {open}"));
        disk.send(Message::Open(OpenDialog::Save));
        let Some(Dialog::Save { name, version, .. }) = disk.editor.dialog.clone() else {
            return Err(TestCaseError::fail(format!("{:?}", disk.editor.dialog)));
        };
        prop_assert_eq!(name, "Master");
        prop_assert_eq!(&version, &format!("v{:04}", saves + 1));
        let project = disk.project();
        prop_assert_eq!(&version, &edit_files::next_working_version(&project, "Master").unwrap());
        // What the save writes is that version.
        let written = edit_files::save_working(&project, "Master", &cut(2), Some(&open), "").unwrap();
        prop_assert_eq!(written, version);
    }

    /// File > Save and Ctrl+S save with no dialog on a working edit, and
    /// changes made while it writes stay unsaved; on an untitled cut they
    /// ask for a name (Save As). The edit saved is noted as the one used
    /// last.
    #[test]
    fn save_is_quiet(changed_meanwhile in any::<bool>(), by_key in any::<bool>()) {
        let mut disk = OnDisk::new(&["Master"], 1, Some("Master"));
        disk.change();
        prop_assert!(disk.editor.doc.dirty());
        let message = if by_key {
            menu_bar::key_message(&disk.editor.menu_state(), Key::Character('s'), Modifiers::COMMAND).expect("Ctrl+S")
        } else {
            Message::QuickSave
        };
        prop_assert_eq!(format!("{message:?}"), "QuickSave");
        prop_assert!(disk.send(message), "nothing was saved");
        prop_assert!(disk.editor.dialog.is_none(), "{:?}", disk.editor.dialog);
        let saved = disk.editor.doc.edit.clone();
        if changed_meanwhile {
            disk.change();
        }
        disk.send(Message::Saved(Ok(("Master".into(), "v0002".into()))));
        prop_assert!(disk.editor.dialog.is_none());
        prop_assert_eq!(&disk.editor.doc.origin, &Origin::Working { name: "Master".into(), version: Some("v0002".into()) });
        prop_assert_eq!(disk.editor.doc.dirty(), changed_meanwhile);
        prop_assert_eq!(disk.editor.doc.dirty(), disk.editor.doc.edit != saved);
        let project_key = th_pipe::storage::slashed(&disk.editor.paths.root);
        prop_assert_eq!(crate::recent_edits::last_in(&disk.recent(), &project_key, &["Master".into()]), Some("Master".into()));

        let mut untitled = OnDisk::new(&["Master"], 1, None);
        prop_assert!(!untitled.send(Message::QuickSave));
        prop_assert!(matches!(untitled.editor.dialog, Some(Dialog::SaveAs { .. })), "{:?}", untitled.editor.dialog);
    }

    /// Save As offers the project's edits: a name typed that is one of
    /// them saves this cut as that edit's next version (Remy could not
    /// save over Master); a new name a new edit; a misspelt one says why
    /// and stays open.
    #[test]
    fn save_as_saves_into_an_existing_edit(saves in 0usize..3, which in 0usize..3) {
        let mut disk = OnDisk::new(&["Master", "Alt"], saves, None);
        disk.change();
        disk.send(Message::Open(OpenDialog::Save));
        let Some(Dialog::SaveAs { edits, .. }) = disk.editor.dialog.clone() else {
            return Err(TestCaseError::fail(format!("{:?}", disk.editor.dialog)));
        };
        let next = format!("v{:04}", saves + 1);
        prop_assert_eq!(edits, vec![("Master".to_owned(), next.clone()), ("Alt".to_owned(), next)]);
        let typed = ["Master", "Fresh", "master"][which];
        disk.send(Message::Text(Field::Name, typed.into()));
        disk.send(Message::Confirm);
        match which {
            0 | 1 => {
                prop_assert!(matches!(&disk.editor.dialog, Some(Dialog::Busy(w)) if w.contains(typed)), "{:?}", disk.editor.dialog);
                disk.send(Message::Saved(Ok((typed.into(), "v0009".into()))));
                prop_assert_eq!(&disk.editor.doc.origin, &Origin::Working { name: typed.into(), version: Some("v0009".into()) });
                prop_assert!(!disk.editor.doc.dirty());
            }
            _ => prop_assert!(matches!(&disk.editor.dialog, Some(Dialog::SaveAs { tried: true, .. })), "{:?}", disk.editor.dialog),
        }
    }

    /// An edit is deleted from the Open dialog after a question that says
    /// what happens; the list then lacks it. Deleting the edit open here
    /// keeps the cut as an untitled edit with its changes unsaved, and the
    /// master edit deleted leaves the project with none.
    #[test]
    fn deleting_an_edit_from_the_open_dialog(here in any::<bool>(), master in any::<bool>()) {
        let mut disk = OnDisk::new(&["Master", "Alt"], 1, Some(if here { "Master" } else { "Alt" }));
        if master {
            th_pipe::master::set_master_edit(&disk.project(), Some("Master")).unwrap();
            disk.editor.bins.master = Some("Master".into());
        }
        disk.send(Message::Open(OpenDialog::Open));
        let listed = matches!(&disk.editor.dialog, Some(Dialog::OpenEdit { edits, .. }) if edits.len() == 2);
        prop_assert!(listed);
        disk.send(Message::AskDeleteEdit("Master".into()));
        let asked = disk.editor.dialog.clone();
        prop_assert!(matches!(&asked, Some(Dialog::DeleteEdit { name, master: m, here: h }) if name == "Master" && *m == master && *h == here), "{:?}", asked);
        disk.send(Message::Confirm);
        prop_assert!(matches!(&disk.editor.dialog, Some(Dialog::Busy(_))));
        // The background's work, then its answer.
        edit_files::delete_edit(&disk.project(), "Master").unwrap();
        disk.send(Message::EditDeleted(Ok(("Master".into(), master))));
        let listed = match &disk.editor.dialog {
            Some(Dialog::OpenEdit { edits, .. }) => edits.iter().map(|e| e.name.clone()).collect::<Vec<_>>(),
            other => return Err(TestCaseError::fail(format!("{other:?}"))),
        };
        prop_assert_eq!(listed, vec!["Alt".to_owned()]);
        prop_assert_eq!(disk.editor.bins.master.is_some(), false);
        if here {
            prop_assert_eq!(&disk.editor.doc.origin, &Origin::Untitled);
            prop_assert!(disk.editor.doc.dirty(), "the cut would close without asking");
        } else {
            prop_assert_eq!(&disk.editor.doc.origin, &Origin::Working { name: "Alt".into(), version: Some("v0001".into()) });
        }
        let said = disk.editor.status.clone().unwrap_or_default().0;
        prop_assert!(said.contains("_deleted"), "{}", said);
    }

    /// A Cinedex started with nothing named opens the project's edit
    /// opened or saved last while it is still there; with none left (or
    /// none noted) it opens untitled, as before. An edit or shots named
    /// open as asked.
    #[test]
    fn starting_opens_the_last_edit(order in any::<bool>(), delete_last in any::<bool>(), named in any::<bool>()) {
        let disk = OnDisk::new(&["Master", "Alt"], 1, None);
        let file = disk.recent();
        let key = th_pipe::storage::slashed(&disk.editor.paths.root);
        let (older, newer) = if order { ("Master", "Alt") } else { ("Alt", "Master") };
        let value = crate::recent_edits::noted(serde_json::Value::Null, &key, older, 100);
        let value = crate::recent_edits::noted(value, &key, newer, 200);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        th_pipe::io::store_pretty_json(&file, &value).unwrap();
        if delete_last {
            edit_files::delete_edit(&disk.project(), newer).unwrap();
        }
        let request = if named { Request { edit: Some(format!("entity:/edits/{older}")), shots: Vec::new() } } else { Request::default() };
        let loaded = read(&disk.editor.paths, &disk.editor.ocio, &request, Some(&file)).expect("it opens");
        let want = if delete_last || named { older } else { newer };
        prop_assert_eq!(&loaded.doc.origin, &Origin::Working { name: want.into(), version: Some("v0001".into()) });
        for left in edit_files::list_edits(&disk.project()).unwrap() {
            edit_files::delete_edit(&disk.project(), &left).unwrap();
        }
        let none_left = read(&disk.editor.paths, &disk.editor.ocio, &Request::default(), Some(&file)).expect("it opens");
        prop_assert_eq!(&none_left.doc.origin, &Origin::Untitled);
    }
}
