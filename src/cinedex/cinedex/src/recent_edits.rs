//! The edits this user opened last, per project: what Play on shot cards
//! in Houdini reads to open the edit the shots are in, not an untitled one
//! (Auguu, 2026-11-22; `tumblepipe.pipe.edits.edit_for_shots`, which takes
//! the master edit first, then the one opened or saved last), and what a
//! Cinedex started with nothing named reopens ([`last_opened`], TP #132).
//!
//! One small JSON file beside the layout file (`layout_prefs`):
//! `{"<project root>": {"<edit>": <seconds since 1970>}}`, the root
//! spelled with forward slashes (`th_pipe::storage::slashed`), as the
//! folded sequences are kept. Every window on an edit notes its edit when
//! it opens and when it saves. A file that cannot be written only loses
//! that note.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

/// The file beside the layout file at `layout`.
pub fn path(layout: &Path) -> PathBuf {
    layout.with_file_name("recent_edits.json")
}

/// `value` (the file's JSON) with edit `name` of `project` opened at `at`
/// seconds, every other edit and project kept. A file that was not an
/// object starts again, and so does a project's entry that was not one.
pub fn noted(value: Value, project: &str, name: &str, at: u64) -> Value {
    let mut all = match value {
        Value::Object(map) => map,
        _ => serde_json::Map::new(),
    };
    let mut edits = match all.remove(project) {
        Some(Value::Object(map)) => map,
        _ => serde_json::Map::new(),
    };
    edits.insert(name.to_owned(), json!(at));
    all.insert(project.to_owned(), Value::Object(edits));
    Value::Object(all)
}

/// The edit of `project` opened or saved last, as `value` says, that is
/// still one of `edits` (the project's edits now): what a Cinedex started
/// with nothing named opens (TP #132). None when no edit of the project was
/// noted, or every one noted is gone. Two noted in the same second: the
/// later name in sort order, so the answer does not hang on the file's
/// order.
pub fn last_opened(value: &Value, project: &str, edits: &[String]) -> Option<String> {
    let noted = value.get(project)?.as_object()?;
    noted
        .iter()
        .filter(|(name, _)| edits.contains(name))
        .filter_map(|(name, at)| Some((at.as_u64()?, name)))
        .max()
        .map(|(_, name)| name.clone())
}

/// [`last_opened`] as the file at `path` says (none when it cannot be read).
pub fn last_in(path: &Path, project: &str, edits: &[String]) -> Option<String> {
    let value = th_pipe::io::load_or_default(path, Value::clone);
    last_opened(&value, project, edits)
}

/// When edit `name` of `project` was last opened, as `value` says.
#[cfg(test)]
fn opened_at(value: &Value, project: &str, name: &str) -> Option<u64> {
    value.get(project)?.get(name)?.as_u64()
}

/// Note in the file at `path` that edit `name` of `project` opened now.
pub fn note(path: &Path, project: &str, name: &str) -> std::io::Result<()> {
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let all = th_pipe::io::load_or_default(path, Value::clone);
    th_pipe::io::store_pretty_json(path, &noted(all, project, name, at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn name() -> impl Strategy<Value = String> {
        "[A-Za-z][A-Za-z0-9]{0,8}"
    }

    proptest! {
        /// Noting an edit sets its time and leaves every other edit, of
        /// its project and of the others, as it was; whatever the file
        /// held before, it is an object of objects after.
        #[test]
        fn noting_an_edit_keeps_the_others(
            before in prop::collection::btree_map(name(), prop::collection::btree_map(name(), 0u64..u64::MAX / 2, 0..4), 0..4),
            project in name(),
            edit in name(),
            at in 0u64..u64::MAX / 2,
            junk in any::<bool>(),
        ) {
            let value = if junk { json!([1, "x"]) } else { json!(before) };
            let after = noted(value, &project, &edit, at);
            prop_assert_eq!(opened_at(&after, &project, &edit), Some(at));
            if !junk {
                for (p, edits) in &before {
                    for (e, t) in edits {
                        if (p, e) != (&project, &edit) {
                            prop_assert_eq!(opened_at(&after, p, e), Some(*t));
                        }
                    }
                }
            }
            prop_assert!(after.as_object().unwrap().values().all(Value::is_object));
        }
    }

    proptest! {
        /// The edit opened last is the one with the newest note among the
        /// project's edits still there: a deleted edit, however recent,
        /// and other projects' edits are never it; with none of the
        /// project's left there is none. Noting one makes it the last.
        #[test]
        fn the_last_edit_is_the_newest_still_there(
            notes in prop::collection::btree_map(name(), 0u64..1000, 0..6),
            others in prop::collection::btree_map(name(), 1000u64..2000, 0..3),
            kept in prop::collection::vec(any::<bool>(), 6),
            fresh in name(),
        ) {
            let value = json!({"P:/show": notes, "P:/other": others});
            let edits: Vec<String> = notes.keys().zip(kept.iter().cycle()).filter(|(_, k)| **k).map(|(n, _)| n.clone()).collect();
            let got = last_opened(&value, "P:/show", &edits);
            let newest = notes.iter().filter(|(n, _)| edits.contains(n)).map(|(n, t)| (*t, n.clone())).max().map(|(_, n)| n);
            prop_assert_eq!(&got, &newest);
            if let Some(name) = &got {
                prop_assert!(edits.contains(name) && notes.contains_key(name));
            }
            prop_assert_eq!(last_opened(&value, "P:/nowhere", &edits), None);
            // Noted now (later than any note), it is the last once it is an edit.
            let after = noted(value, "P:/show", &fresh, 5000);
            let mut with = edits.clone();
            with.push(fresh.clone());
            prop_assert_eq!(last_opened(&after, "P:/show", &with), Some(fresh.clone()));
            let without: Vec<String> = edits.iter().filter(|e| **e != fresh).cloned().collect();
            prop_assert_ne!(last_opened(&after, "P:/show", &without), Some(fresh));
        }
    }

    #[test]
    fn a_project_entry_that_is_not_an_object_starts_again() {
        let after = noted(json!({"P:/show": 3, "P:/other": {"cut": 7}}), "P:/show", "cut", 9);
        assert_eq!(after, json!({"P:/show": {"cut": 9}, "P:/other": {"cut": 7}}));
    }

    #[test]
    fn the_file_is_written_whole_beside_the_layout() {
        let dir = tempfile::tempdir().unwrap();
        let file = path(&dir.path().join("cinedex").join("layout.json"));
        assert_eq!(file.file_name().unwrap(), "recent_edits.json");
        note(&file, "P:/show", "cut").unwrap();
        note(&file, "P:/show", "other").unwrap();
        let value: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert!(opened_at(&value, "P:/show", "cut").is_some() && opened_at(&value, "P:/show", "other").is_some());
    }
}
