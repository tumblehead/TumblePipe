//! An edit's files (`designs/edit-entity.md` §2.1, §2.2, §4).
//!
//! - **Working versions**: `edits:/<name>/edit/<name>_edit_vNNNN.json`, the
//!   working document, each with the workfile sidecar
//!   `_context/vNNNN.json` (user, timestamp, from and to version, note), as
//!   a hip save writes (`pipe.context.save_context`). A save is always the
//!   next version: one past the highest file there, never written over.
//! - **Autosave**: `<name>_edit_autosave.json` beside them, the document as
//!   it stood, for recovery after a crash.
//! - **Published versions**: `export:/edits/<name>/default/edit/vNNNN/`, the
//!   frozen document `<name>_edit_vNNNN.json`, its OpenTimelineIO
//!   `<name>_edit_vNNNN.otio`, and `context.json` last (the export context
//!   `pipe.context.save_export_context` writes, with the note): a version
//!   without it is unfinished and not listed.
//!
//! The edit's entity, `entity:/edits/<name>`, is created on its first save
//! ([`create_edit`]).

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use th_edit::document::{FrozenEdit, WorkingEdit};

use crate::Project;
use crate::io::{VERSION_MARKER, store_json};
use crate::naming::{entity_name_problem, is_valid_version_name, version_key, version_name};
use crate::uri::Uri;
use crate::versions::{is_finished_version, list_version_paths, next_version_path};

/// The edits' one department.
pub const DEPARTMENT: &str = "edit";
/// The channel published edits go to.
pub const CHANNEL: &str = "default";
/// The working versions' sidecar folder.
pub const CONTEXT_DIR: &str = "_context";

/// Who saves: TumblePipe's `TH_USER` (never the OS account), else blank.
pub fn user_name() -> String {
    std::env::var("TH_USER").unwrap_or_default()
}

/// The edit `entity:/edits/<name>`.
pub fn edit_uri(name: &str) -> Uri {
    Uri::new("entity", ["edits", name])
}

/// The name of edit `uri`, or why it is not an edit.
pub fn edit_name(uri: &Uri) -> Result<String, String> {
    match uri.segments.as_slice() {
        [kind, name] if uri.purpose == "entity" && kind == "edits" => Ok(name.clone()),
        _ => Err(format!("{uri} is not an edit")),
    }
}

/// Create the edit `name`, refusing a name not of letters and digits, one
/// that exists and a case variant of one that does.
pub fn create_edit(project: &Project, name: &str) -> Result<Uri, String> {
    if let Some(problem) = entity_name_problem(name) {
        return Err(format!("{name:?}: an edit's name {problem}"));
    }
    let uri = edit_uri(name);
    project.config.add_entity(&uri, Map::new()).map_err(|e| e.to_string())?;
    Ok(uri)
}

/// The edits the project has, by name.
pub fn list_edits(project: &Project) -> Result<Vec<String>, String> {
    project.config.child_names(&Uri::new("entity", ["edits"])).map_err(|e| e.to_string())
}

/// Where edit `name`'s working versions are.
pub fn working_dir(project: &Project, name: &str) -> Result<PathBuf, String> {
    project.storage.path("edits", &[name, DEPARTMENT]).map_err(|e| e.to_string())
}

fn working_file(name: &str, version: &str) -> String {
    format!("{name}_{DEPARTMENT}_{version}.json")
}

/// Edit `name`'s working version `version`.
pub fn working_path(project: &Project, name: &str, version: &str) -> Result<PathBuf, String> {
    Ok(working_dir(project, name)?.join(working_file(name, version)))
}

/// Edit `name`'s working versions, oldest first.
pub fn working_versions(project: &Project, name: &str) -> Result<Vec<String>, String> {
    let dir = working_dir(project, name)?;
    let prefix = format!("{name}_{DEPARTMENT}_");
    let Ok(entries) = std::fs::read_dir(&dir) else { return Ok(Vec::new()) };
    let mut versions: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            let version = file.strip_prefix(&prefix)?.strip_suffix(".json")?.to_owned();
            is_valid_version_name(&version).then_some(version)
        })
        .collect();
    versions.sort_by_key(|v| version_key(v));
    Ok(versions)
}

/// What a working version's sidecar says.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Saved {
    pub user: String,
    pub timestamp: String,
    pub note: String,
}

/// The sidecar of working version `version` (blank when it has none).
pub fn working_context(project: &Project, name: &str, version: &str) -> Result<Saved, String> {
    let path = working_dir(project, name)?.join(CONTEXT_DIR).join(format!("{version}.json"));
    let Ok(text) = std::fs::read_to_string(&path) else { return Ok(Saved::default()) };
    let value: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let field = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    Ok(Saved { user: field("user"), timestamp: field("timestamp"), note: field("note") })
}

/// Read working version `version` of edit `name`.
pub fn load_working(project: &Project, name: &str, version: &str) -> Result<WorkingEdit, String> {
    let path = working_path(project, name, version)?;
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    WorkingEdit::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The working version a save writes after `versions` (an edit's, in any
/// order): one past the highest, `v0001` for an edit never saved. What the
/// Save dialog names and [`save_working`] writes are both this.
pub fn next_version_after(versions: &[String]) -> String {
    version_name(versions.iter().map(|v| version_key(v)).max().map_or(1, |highest| highest + 1))
}

/// The working version a save of edit `name` would write now.
pub fn next_working_version(project: &Project, name: &str) -> Result<String, String> {
    Ok(next_version_after(&working_versions(project, name)?))
}

/// Where a cut is saved, as the name typed for it says: a new edit, or an
/// edit the project has, whose next version it becomes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveTarget {
    New(String),
    Existing(String),
}

/// Where a save under the name `typed` goes, the project's edits being
/// `edits`: the edit of that name when there is one (spaces around the name
/// ignored), else a new edit. Refused: a name not of letters and digits,
/// and a case variant of an edit's name (the config refuses those as new
/// edits, and guessing which edit was meant is not done).
pub fn save_target(typed: &str, edits: &[String]) -> Result<SaveTarget, String> {
    let name = typed.trim();
    if let Some(problem) = entity_name_problem(name) {
        return Err(format!("An edit's name {problem}"));
    }
    if edits.iter().any(|e| e == name) {
        return Ok(SaveTarget::Existing(name.to_owned()));
    }
    if let Some(other) = edits.iter().find(|e| e.eq_ignore_ascii_case(name)) {
        return Err(format!("There is an edit {other}: type its name as it is spelled to save into it"));
    }
    Ok(SaveTarget::New(name.to_owned()))
}

/// Delete edit `name`: its folders (working versions, autosave, published
/// versions) move to the storage roots' `_deleted/<stamp>/` folders, all
/// or nothing ([`crate::entities::delete_entity`]), and it leaves the
/// project's edits. The master edit stops being the master. The folders
/// moved, `(from, to)`.
pub fn delete_edit(project: &Project, name: &str) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    if !list_edits(project)?.iter().any(|e| e == name) {
        return Err(format!("there is no edit {name}"));
    }
    let was_master = crate::master::master_edit(project)?.as_deref() == Some(name);
    let moved = crate::entities::delete_entity(project, &edit_uri(name), &crate::entities::archive_stamp()).map_err(|e| e.to_string())?;
    if was_master {
        crate::master::set_master_edit(project, None)?;
    }
    Ok(moved)
}

/// Write `contents` to `path`, which must not exist yet.
fn write_new(path: &Path, contents: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    file.write_all(contents).map_err(|e| format!("{}: {e}", path.display()))
}

/// Save `edit` as edit `name`'s next working version, opened from `from`
/// (None for a new edit), with `note`: the new version.
pub fn save_working(project: &Project, name: &str, edit: &WorkingEdit, from: Option<&str>, note: &str) -> Result<String, String> {
    let dir = working_dir(project, name)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // One past the highest, retried if another saver takes it first.
    for _ in 0..16 {
        let version = next_version_after(&working_versions(project, name)?);
        match write_new(&dir.join(working_file(name, &version)), edit.to_json().as_bytes()) {
            Ok(()) => {
                let context = json!({
                    "user": user_name(),
                    "timestamp": chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.6f").to_string(),
                    "from_version": from,
                    "to_version": version,
                    "producer": producer(),
                    "extension": "json",
                    "note": note,
                });
                store_json(&dir.join(CONTEXT_DIR).join(format!("{version}.json")), &context).map_err(|e| e.to_string())?;
                // Written last, as a Houdini workfile commit is, so open
                // Asset Browsers rebuild the edit's card.
                crate::events::announce(&project.config_path, crate::events::WORKFILE, &edit_uri(name).to_string(), DEPARTMENT);
                return Ok(version);
            }
            Err(_) if dir.join(working_file(name, &version)).exists() => continue,
            Err(e) => return Err(e),
        }
    }
    Err(format!("{}: could not find a free version to save to", dir.display()))
}

/// Where edit `name`'s autosave is.
pub fn autosave_path(project: &Project, name: &str) -> Result<PathBuf, String> {
    Ok(working_dir(project, name)?.join(format!("{name}_{DEPARTMENT}_autosave.json")))
}

/// Keep `edit` as edit `name`'s autosave.
pub fn autosave(project: &Project, name: &str, edit: &WorkingEdit) -> Result<(), String> {
    let path = autosave_path(project, name)?;
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let partial = path.with_extension("json.partial");
    std::fs::write(&partial, edit.to_json()).map_err(|e| format!("{}: {e}", partial.display()))?;
    crate::io::replace_file(&partial, &path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Edit `name`'s autosave, when there is one newer than its newest working
/// version (a session that ended without saving).
pub fn recoverable(project: &Project, name: &str) -> Result<Option<WorkingEdit>, String> {
    let path = autosave_path(project, name)?;
    let Ok(saved) = std::fs::metadata(&path).and_then(|m| m.modified()) else { return Ok(None) };
    if let Some(latest) = working_versions(project, name)?.last() {
        let newest = std::fs::metadata(working_path(project, name, latest)?).and_then(|m| m.modified()).ok();
        if newest.is_some_and(|n| n >= saved) {
            return Ok(None);
        }
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    WorkingEdit::parse(&text).map(Some).map_err(|e| format!("{}: {e}", path.display()))
}

/// Drop edit `name`'s autosave (after a save, or a recovery declined).
pub fn discard_autosave(project: &Project, name: &str) -> Result<(), String> {
    match std::fs::remove_file(autosave_path(project, name)?) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

/// Where edit `name`'s published versions are.
pub fn export_dir(project: &Project, name: &str) -> Result<PathBuf, String> {
    project.storage.path("export", &["edits", name, CHANNEL, DEPARTMENT]).map_err(|e| e.to_string())
}

/// Edit `name`'s finished published versions, oldest first.
pub fn published_versions(project: &Project, name: &str) -> Result<Vec<String>, String> {
    Ok(list_version_paths(&export_dir(project, name)?)
        .into_iter()
        .filter(|p| is_finished_version(p))
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect())
}

/// Published version `version` of edit `name`: its document's path.
pub fn published_path(project: &Project, name: &str, version: &str) -> Result<PathBuf, String> {
    Ok(export_dir(project, name)?.join(version).join(working_file(name, version)))
}

/// Read published version `version` of edit `name`.
pub fn load_published(project: &Project, name: &str, version: &str) -> Result<FrozenEdit, String> {
    let path = published_path(project, name, version)?;
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    FrozenEdit::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// `to` as a hard link to `from`, or a copy where a link cannot be made
/// (another drive, a share without links).
fn link_or_copy(from: &Path, to: &Path) -> Result<(), String> {
    if std::fs::hard_link(from, to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to).map(|_| ()).map_err(|e| format!("linking {} into the publish: {e}", from.display()))
}

/// The `producer` block the edit's files record.
fn producer() -> Value {
    json!({"app": "cinedex", "version": env!("CARGO_PKG_VERSION")})
}

/// Publish `edit` as edit `name`'s next version, with `note`: the document,
/// the movies it plays linked under names of their own in `media/`
/// (`th_edit::otio::movie_links`: Resolve takes same-named movies for one),
/// its OTIO referring to them, and `context.json` last. The new version.
pub fn publish(project: &Project, name: &str, edit: &FrozenEdit, note: &str) -> Result<String, String> {
    let root = export_dir(project, name)?;
    std::fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
    let dir = next_version_path(&root);
    std::fs::create_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let version = dir.file_name().unwrap().to_string_lossy().into_owned();
    let stem = format!("{name}_{DEPARTMENT}_{version}");
    write_new(&dir.join(format!("{stem}.json")), edit.to_json().as_bytes())?;
    let mut otio = th_edit::otio::timeline(edit, &format!("{name} {version}"));
    let links = th_edit::otio::movie_links(edit);
    if !links.is_empty() {
        let media = dir.join("media");
        std::fs::create_dir(&media).map_err(|e| format!("{}: {e}", media.display()))?;
        let mut to = std::collections::BTreeMap::new();
        for (path, file) in &links {
            let link = media.join(file);
            link_or_copy(Path::new(path), &link)?;
            to.insert(path.clone(), link.to_string_lossy().into_owned());
        }
        th_edit::otio::relink(&mut otio, &to);
    }
    write_new(&dir.join(format!("{stem}.otio")), serde_json::to_string_pretty(&otio).expect("OTIO serializes").as_bytes())?;
    let context = json!({
        "uri": edit_uri(name).to_string(),
        "department": DEPARTMENT,
        "channel": CHANNEL,
        "version": version,
        "timestamp": chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.6f").to_string(),
        "user": user_name(),
        "producer": producer(),
        "note": note,
    });
    store_json(&dir.join(VERSION_MARKER), &context).map_err(|e| e.to_string())?;
    crate::events::announce(&project.config_path, crate::events::EXPORT, &edit_uri(name).to_string(), DEPARTMENT);
    Ok(version)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::make_project;
    use th_edit::document::{FrozenSource, Source, Track, VideoClip};

    fn working() -> WorkingEdit {
        let mut edit = WorkingEdit::new(24, [1920, 1080], "01:00:00:00");
        let slug = Source::Slug { text: "title".into() };
        edit.video.push(Track {
            color: None,
            name: "V1".into(),
            clips: vec![VideoClip {
                at: 0,
                duration: 24,
                source_in: 0,
                source: slug,
                fade_in: 0,
                fade_out: 0,
                opacity: 1.0,
                transform: Default::default(),
                original: None,
            }],
        });
        edit
    }

    #[test]
    fn saves_are_new_versions_with_their_note() {
        let (_dir, root) = make_project();
        let project = Project::open(&root, &root).unwrap();
        assert_eq!(create_edit(&project, "Main").unwrap().to_string(), "entity:/edits/Main");
        assert!(create_edit(&project, "Main").is_err(), "it exists");
        assert!(create_edit(&project, "main").is_err(), "a case variant");
        assert!(create_edit(&project, "Bad name").is_err());
        let project = Project::open(&root, &root).unwrap();
        assert_eq!(list_edits(&project).unwrap(), ["Main"]);

        assert_eq!(working_versions(&project, "Main").unwrap(), Vec::<String>::new());
        let mut edit = working();
        assert_eq!(save_working(&project, "Main", &edit, None, "first cut").unwrap(), "v0001");
        edit.video[0].clips[0].duration = 48;
        assert_eq!(save_working(&project, "Main", &edit, Some("v0001"), "").unwrap(), "v0002");
        assert_eq!(working_versions(&project, "Main").unwrap(), ["v0001", "v0002"]);
        assert_eq!(load_working(&project, "Main", "v0002").unwrap(), edit);
        assert_eq!(working_context(&project, "Main", "v0001").unwrap().note, "first cut");
        let path = working_path(&project, "Main", "v0001").unwrap();
        assert!(path.ends_with("edits/Main/edit/Main_edit_v0001.json"), "{}", path.display());
    }

    #[test]
    fn an_autosave_newer_than_the_last_save_is_recoverable() {
        let (_dir, root) = make_project();
        let project = Project::open(&root, &root).unwrap();
        let edit = working();
        assert_eq!(recoverable(&project, "Main").unwrap(), None);
        autosave(&project, "Main", &edit).unwrap();
        assert_eq!(recoverable(&project, "Main").unwrap(), Some(edit.clone()));
        std::thread::sleep(std::time::Duration::from_millis(20));
        save_working(&project, "Main", &edit, None, "").unwrap();
        assert_eq!(recoverable(&project, "Main").unwrap(), None, "saved since");
        discard_autosave(&project, "Main").unwrap();
        discard_autosave(&project, "Main").unwrap();
        assert!(!autosave_path(&project, "Main").unwrap().exists());
    }

    #[test]
    fn a_publish_is_finished_by_its_context() {
        let (_dir, root) = make_project();
        let project = Project::open(&root, &root).unwrap();
        let mut edit = FrozenEdit::new(24, [1920, 1080], "01:00:00:00");
        let slug = FrozenSource::Slug { text: "title".into() };
        edit.video.push(Track {
            color: None,
            name: "V1".into(),
            clips: vec![VideoClip {
                at: 0,
                duration: 24,
                source_in: 0,
                source: slug,
                fade_in: 0,
                fade_out: 0,
                opacity: 1.0,
                transform: Default::default(),
                original: None,
            }],
        });
        assert_eq!(publish(&project, "Main", &edit, "for review").unwrap(), "v0001");
        // An unfinished version (no context.json) is skipped, and the next
        // publish goes past it.
        std::fs::create_dir(export_dir(&project, "Main").unwrap().join("v0002")).unwrap();
        assert_eq!(published_versions(&project, "Main").unwrap(), ["v0001"]);
        assert_eq!(publish(&project, "Main", &edit, "").unwrap(), "v0003");
        assert_eq!(load_published(&project, "Main", "v0003").unwrap(), edit);
        let dir = export_dir(&project, "Main").unwrap().join("v0001");
        assert!(dir.join("Main_edit_v0001.otio").is_file());
        let context: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("context.json")).unwrap()).unwrap();
        assert_eq!(context["uri"], "entity:/edits/Main");
        assert_eq!(context["note"], "for review");
        assert!(dir.ends_with("edits/Main/default/edit/v0001"), "{}", dir.display());
        assert!(!dir.join("media").exists(), "no movies, no media folder");
    }

    /// Two shots' playblasts, both `v0001.mp4`: the publish links each
    /// under its own name, and its OTIO refers to the links.
    #[test]
    fn a_publish_links_its_movies_under_names_of_their_own() {
        use th_edit::document::{FrozenTake, TakeKind, Version};
        let (dir, root) = make_project();
        let project = Project::open(&root, &root).unwrap();
        let mut edit = FrozenEdit::new(24, [1920, 1080], "01:00:00:00");
        let mut clips = Vec::new();
        for (i, shot) in ["010", "020"].iter().enumerate() {
            let movie = dir.path().join("render").join(shot).join("v0001.mp4");
            std::fs::create_dir_all(movie.parent().unwrap()).unwrap();
            std::fs::write(&movie, format!("movie of {shot}")).unwrap();
            let take = FrozenTake {
                department: "animation".into(),
                kind: TakeKind::Playblast,
                layer: None,
                version: Version::try_from("v0001".to_string()).unwrap(),
                media: th_playlist::Media::Movie { path: movie.to_string_lossy().into_owned() },
            };
            let source = FrozenSource::Shot { shot: format!("entity:/shots/S/{shot}"), take: Some(take) };
            clips.push(VideoClip {
                at: i as i64 * 10,
                duration: 10,
                source_in: 1001,
                source,
                fade_in: 0,
                fade_out: 0,
                opacity: 1.0,
                transform: Default::default(),
                original: None,
            });
        }
        edit.video.push(Track { name: "V1".into(), clips, color: None });
        publish(&project, "Main", &edit, "").unwrap();
        let out = export_dir(&project, "Main").unwrap().join("v0001");
        let otio = std::fs::read_to_string(out.join("Main_edit_v0001.otio")).unwrap();
        for shot in ["010", "020"] {
            let link = out.join("media").join(format!("S_{shot}_animation_playblast_v0001.mp4"));
            assert_eq!(std::fs::read_to_string(&link).unwrap(), format!("movie of {shot}"));
            assert!(otio.contains(&th_edit::otio::file_url(&link.to_string_lossy())), "{otio}");
        }
        // The references, not the clips' metadata (which keeps the take as
        // the edit has it, paths included).
        let mut urls = Vec::new();
        fn targets(v: &Value, out: &mut Vec<String>) {
            match v {
                Value::Object(m) => {
                    if let Some(url) = m.get("target_url").and_then(Value::as_str) {
                        out.push(url.to_owned());
                    }
                    m.values().for_each(|c| targets(c, out));
                }
                Value::Array(a) => a.iter().for_each(|c| targets(c, out)),
                _ => {}
            }
        }
        targets(&serde_json::from_str(&otio).unwrap(), &mut urls);
        assert_eq!(urls.len(), 2, "{otio}");
        assert!(urls.iter().all(|u| u.contains("/media/S_")), "no movie referred to by its own name: {urls:?}");
        // The edit document keeps the movies' own paths.
        assert_eq!(load_published(&project, "Main", "v0001").unwrap(), edit);
    }

    /// The path a `file:` URL (`th_edit::otio::file_url`) names.
    fn url_path(url: &str) -> String {
        let rest = url.strip_prefix("file://").unwrap();
        let rest = if rest.as_bytes().get(2) == Some(&b':') { &rest[1..] } else { rest };
        rest.replace("%20", " ").replace("%23", "#").replace("%25", "%")
    }

    /// `path` as the `file:` URL a publish wrote for it up to Cinedex
    /// 1.112.0: forward slashes, only `%`, a space and `#` escaped, a drive
    /// letter after `file:///`.
    fn url_before(path: &str) -> String {
        let slashed = path.replace('\\', "/");
        let escaped = slashed.replace('%', "%25").replace(' ', "%20").replace('#', "%23");
        if escaped.starts_with('/') { format!("file://{escaped}") } else { format!("file:///{escaped}") }
    }

    /// An edit of shot clips playing `movies` (indices into the files
    /// `make_movies` wrote), each a playblast of shot `S/0<n>0`.
    fn edit_of(clips: &[(usize, usize)], movies: &[PathBuf]) -> FrozenEdit {
        use th_edit::document::{FrozenTake, TakeKind, Version};
        let mut edit = FrozenEdit::new(24, [1920, 1080], "01:00:00:00");
        let clips = clips
            .iter()
            .enumerate()
            .map(|(i, &(shot, movie))| {
                let take = FrozenTake {
                    department: "animation".into(),
                    kind: TakeKind::Playblast,
                    layer: None,
                    version: Version::try_from("v0001".to_string()).unwrap(),
                    media: th_playlist::Media::Movie { path: movies[movie].to_string_lossy().into_owned() },
                };
                let source = FrozenSource::Shot { shot: format!("entity:/shots/S/0{shot}0"), take: Some(take) };
                VideoClip {
                    at: i as i64 * 10,
                    duration: 10,
                    source_in: 1001,
                    source,
                    fade_in: 0,
                    fade_out: 0,
                    opacity: 1.0,
                    transform: Default::default(),
                    original: None,
                }
            })
            .collect();
        edit.video.push(Track { name: "V1".into(), clips, color: None });
        edit
    }

    /// Movies in folders of their own, every one named `v0001.mp4` or
    /// `v0002.mp4`, each holding its own path (or `" "` in its folder name).
    fn make_movies(root: &Path, count: usize) -> Vec<PathBuf> {
        (0..count)
            .map(|i| {
                let movie = root.join("render").join(format!("shot {i}#")).join(format!("v000{}.mp4", 1 + i % 2));
                std::fs::create_dir_all(movie.parent().unwrap()).unwrap();
                std::fs::write(&movie, movie.to_string_lossy().as_bytes()).unwrap();
                movie
            })
            .collect()
    }

    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]

        /// Whatever shots and movies a cut plays, every movie its OTIO refers
        /// to is a file in the version's `media/` holding that clip's own
        /// movie, and `media/` holds nothing the OTIO does not refer to.
        #[test]
        fn the_otio_opens_each_clips_own_movie(count in 1usize..5, clips in prop::collection::vec((0usize..3, 0usize..5), 1..8)) {
            let (dir, root) = make_project();
            let project = Project::open(&root, &root).unwrap();
            let movies = make_movies(dir.path(), count);
            let clips: Vec<(usize, usize)> = clips.into_iter().map(|(s, m)| (s, m % count)).collect();
            publish(&project, "Main", &edit_of(&clips, &movies), "").unwrap();
            let out = export_dir(&project, "Main").unwrap().join("v0001");
            let otio: Value = serde_json::from_str(&std::fs::read_to_string(out.join("Main_edit_v0001.otio")).unwrap()).unwrap();
            let mut referred = std::collections::BTreeSet::new();
            let items = otio["tracks"]["children"][0]["children"].as_array().unwrap().clone();
            let shown: Vec<&Value> = items.iter().filter(|c| c["OTIO_SCHEMA"] == "Clip.2").collect();
            prop_assert_eq!(shown.len(), clips.len());
            for clip in shown {
                let own = clip["metadata"]["tumblepipe"]["media"]["path"].as_str().unwrap();
                let url = clip["media_references"]["DEFAULT_MEDIA"]["target_url"].as_str().unwrap();
                let link = PathBuf::from(url_path(url));
                let media = out.join("media");
                prop_assert_eq!(link.parent(), Some(media.as_path()), "{} is not in media/", url);
                prop_assert_eq!(std::fs::read(&link).unwrap(), std::fs::read(own).unwrap(), "{} is not {}", url, own);
                referred.insert(link.file_name().unwrap().to_owned());
            }
            let held: std::collections::BTreeSet<_> = std::fs::read_dir(out.join("media")).unwrap().map(|e| e.unwrap().file_name()).collect();
            prop_assert_eq!(held, referred);
        }

        /// A publish from a project on an ordinary path (letters, digits,
        /// `_`, `-`, `.`, `~`, spaces, `#` and `%`, on a drive or a POSIX
        /// root) refers to its movies by the very URLs it did before UNC
        /// and non-ASCII paths got URLs of their own (Cinedex up to
        /// 1.112.0, `url_before`): what Resolve opened then it opens now.
        /// And a clip that is moved, scaled or turned is published as
        /// that: the document reads back as the edit, and the OTIO keeps
        /// the transform in the clip's metadata.
        #[test]
        fn a_publish_on_an_ordinary_path_refers_to_its_movies_as_it_always_did(
            show in "[A-Za-z0-9_~-]{1,4}[ .#%~a-z0-9]{0,6}[a-z0-9#%~]",
            clips in prop::collection::vec((0usize..3, 0usize..3), 1..5),
            moved in prop::collection::vec(prop::option::of((-10f64..=10.0, 0.01f64..=100.0, -3600f64..=3600.0)), 5),
        ) {
            let (dir, made) = make_project();
            let root = dir.path().join(&show);
            std::fs::rename(&made, &root).unwrap();
            let project = Project::open(&root, &root).unwrap();
            let movies = make_movies(dir.path(), 3);
            let mut edit = edit_of(&clips, &movies);
            for (clip, moved) in edit.video[0].clips.iter_mut().zip(&moved) {
                if let Some((x, scale, rotation)) = *moved {
                    clip.transform = th_edit::Transform { x, y: -x / 2.0, scale, rotation };
                }
            }
            publish(&project, "Main", &edit, "").unwrap();
            prop_assert_eq!(&load_published(&project, "Main", "v0001").unwrap(), &edit);
            let out = export_dir(&project, "Main").unwrap().join("v0001");
            let ordinary = |c: char| c.is_ascii_alphanumeric() || "_-.~ #%/\\:".contains(c);
            if !out.to_string_lossy().chars().all(ordinary) {
                // This machine's temporary folder is not on an ordinary path.
                return Ok(());
            }
            let otio: Value = serde_json::from_str(&std::fs::read_to_string(out.join("Main_edit_v0001.otio")).unwrap()).unwrap();
            let links = th_edit::otio::movie_links(&edit);
            let items = otio["tracks"]["children"][0]["children"].as_array().unwrap().clone();
            let shown: Vec<&Value> = items.iter().filter(|c| c["OTIO_SCHEMA"] == "Clip.2").collect();
            prop_assert_eq!(shown.len(), edit.video[0].clips.len());
            for (item, clip) in shown.iter().zip(&edit.video[0].clips) {
                let own = item["metadata"]["tumblepipe"]["media"]["path"].as_str().unwrap();
                let link = out.join("media").join(&links[own]);
                let url = item["media_references"]["DEFAULT_MEDIA"]["target_url"].as_str().unwrap();
                prop_assert_eq!(url, url_before(&link.to_string_lossy()));
                let kept = item["metadata"]["tumblepipe"].get("transform").cloned();
                let want = (!clip.transform.is_identity()).then(|| serde_json::to_value(clip.transform).unwrap());
                prop_assert_eq!(kept, want);
            }
        }

        /// A publish whose movie is gone fails, and leaves no finished
        /// version behind; the next publish takes the version after it.
        #[test]
        fn a_publish_that_cannot_link_a_movie_is_not_finished(count in 1usize..4, gone in 0usize..4) {
            let (dir, root) = make_project();
            let project = Project::open(&root, &root).unwrap();
            let movies = make_movies(dir.path(), count);
            let clips: Vec<(usize, usize)> = (0..count).map(|m| (m % 3, m)).collect();
            let edit = edit_of(&clips, &movies);
            std::fs::remove_file(&movies[gone % count]).unwrap();
            prop_assert!(publish(&project, "Main", &edit, "").is_err());
            prop_assert!(published_versions(&project, "Main").unwrap().is_empty());
            std::fs::write(&movies[gone % count], b"back").unwrap();
            prop_assert_eq!(publish(&project, "Main", &edit, "").unwrap(), "v0002");
            prop_assert_eq!(published_versions(&project, "Main").unwrap(), ["v0002"]);
        }

        /// Issue #27: a Save or Publish from the editor wrote its files but
        /// told nobody, so an open Asset Browser kept showing the edit's old
        /// working and published versions. Every save announces one workfile
        /// change and every publish one export change of that edit, in the
        /// order they happened; a failed publish announces nothing.
        #[test]
        fn every_save_and_publish_announces_the_edit(steps in prop::collection::vec((any::<bool>(), 0usize..2), 0..6)) {
            let (dir, root) = make_project();
            let project = Project::open(&root, &root).unwrap();
            let movies = make_movies(dir.path(), 1);
            let journal = dir.path().join("events").join(crate::events::JOURNAL_NAME);
            crate::events::TEST_JOURNAL.with(|j| *j.borrow_mut() = Some(journal.clone()));
            let names = ["Main", "Alt"];
            let mut want = Vec::new();
            for (save, which) in &steps {
                let name = names[*which];
                if *save {
                    save_working(&project, name, &working(), None, "").unwrap();
                    want.push(("workfile".to_owned(), edit_uri(name).to_string()));
                } else {
                    publish(&project, name, &edit_of(&[(0, 0)], &movies), "").unwrap();
                    want.push(("export".to_owned(), edit_uri(name).to_string()));
                }
            }
            std::fs::remove_file(&movies[0]).unwrap();
            prop_assert!(publish(&project, "Main", &edit_of(&[(0, 0)], &movies), "").is_err());
            crate::events::TEST_JOURNAL.with(|j| *j.borrow_mut() = None);
            let key = crate::events::project_key(&project.config_path);
            let got: Vec<(String, String)> = match std::fs::read(&journal) {
                Err(_) => vec![],
                Ok(bytes) => bytes
                    .split(|&b| b == b'\n')
                    .skip(1)
                    .filter(|l| !l.is_empty())
                    .map(|l| {
                        let v: Value = serde_json::from_slice(l).unwrap();
                        assert_eq!((v["project"].as_str(), v["detail"].as_str()), (Some(key.as_str()), Some(DEPARTMENT)));
                        (v["kind"].as_str().unwrap().to_owned(), v["uri"].as_str().unwrap().to_owned())
                    })
                    .collect(),
            };
            prop_assert_eq!(got, want);
        }
    }

    mod managing {
        use super::*;

        fn name() -> impl Strategy<Value = String> {
            "[A-Z][a-z]{1,6}[0-9]?"
        }

        proptest! {
            #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]

            /// The version the Save dialog names is the one the save
            /// writes: one past the highest there, whatever versions an
            /// edit has (gaps, any order), so never one already there.
            #[test]
            fn the_named_version_is_the_one_a_save_writes(codes in prop::collection::btree_set(1u64..40, 0..5)) {
                let (_dir, root) = make_project();
                let project = Project::open(&root, &root).unwrap();
                create_edit(&project, "Main").unwrap();
                let project = Project::open(&root, &root).unwrap();
                let dir = working_dir(&project, "Main").unwrap();
                std::fs::create_dir_all(&dir).unwrap();
                for code in &codes {
                    std::fs::write(dir.join(working_file("Main", &version_name(*code))), working().to_json()).unwrap();
                }
                let named = next_working_version(&project, "Main").unwrap();
                let versions = working_versions(&project, "Main").unwrap();
                prop_assert!(!versions.contains(&named));
                prop_assert!(versions.iter().all(|v| version_key(v) < version_key(&named)));
                let written = save_working(&project, "Main", &working(), versions.last().map(String::as_str), "").unwrap();
                prop_assert_eq!(&written, &named);
                prop_assert_eq!(next_working_version(&project, "Main").unwrap(), next_version_after(&[written]));
            }

            /// A typed name saves into the edit of that name when there
            /// is one, else into a new edit; a name of other characters,
            /// and another spelling of an edit's name, are refused.
            #[test]
            fn a_typed_name_finds_its_edit(edits in prop::collection::btree_set(name(), 0..5), typed in name(), pad in "[ ]{0,2}", pick in any::<prop::sample::Index>()) {
                let edits: Vec<String> = edits.into_iter().collect();
                let padded = format!("{pad}{typed}{pad}");
                let got = save_target(&padded, &edits);
                if edits.contains(&typed) {
                    prop_assert_eq!(got, Ok(SaveTarget::Existing(typed.clone())));
                } else if edits.iter().any(|e| e.eq_ignore_ascii_case(&typed)) {
                    prop_assert!(got.is_err());
                } else {
                    prop_assert_eq!(got, Ok(SaveTarget::New(typed.clone())));
                }
                if !edits.is_empty() {
                    let some = pick.get(&edits);
                    prop_assert_eq!(save_target(some, &edits), Ok(SaveTarget::Existing(some.clone())));
                    let shouted = some.to_uppercase();
                    if !edits.contains(&shouted) {
                        prop_assert!(save_target(&shouted, &edits).is_err(), "{} saved beside {}", shouted, some);
                    }
                }
                let spaced = format!("{typed} cut");
                prop_assert!(save_target(&spaced, &edits).is_err());
                prop_assert!(save_target("", &edits).is_err());
            }

            /// Deleting an edit takes it out of the project's edits and
            /// moves its folders to `_deleted`, leaving every other edit
            /// and its versions as they were; the master stops being the
            /// master when it is the one deleted, and a new edit of the
            /// same name starts again at v0001.
            #[test]
            fn deleting_an_edit_leaves_the_others(edits in prop::collection::btree_set(name(), 1..4), pick in any::<prop::sample::Index>(), master in any::<prop::sample::Index>(), saves in 1usize..3) {
                let (_dir, root) = make_project();
                let project = Project::open(&root, &root).unwrap();
                let edits: Vec<String> = edits.into_iter().collect();
                for e in &edits {
                    create_edit(&Project::open(&root, &root).unwrap(), e).unwrap();
                }
                let project_now = || Project::open(&root, &root).unwrap();
                for e in &edits {
                    for _ in 0..saves {
                        save_working(&project_now(), e, &working(), None, "").unwrap();
                    }
                }
                drop(project);
                let gone = pick.get(&edits).clone();
                let master = master.get(&edits).clone();
                crate::master::set_master_edit(&project_now(), Some(&master)).unwrap();
                let moved = delete_edit(&project_now(), &gone).unwrap();
                prop_assert!(!moved.is_empty());
                for (from, to) in &moved {
                    prop_assert!(!from.exists() && to.exists());
                    prop_assert!(crate::storage::slashed(to).contains("/_deleted/"));
                }
                let project = project_now();
                let left = list_edits(&project).unwrap();
                prop_assert!(!left.contains(&gone));
                for e in edits.iter().filter(|e| **e != gone) {
                    prop_assert!(left.contains(e));
                    prop_assert_eq!(working_versions(&project, e).unwrap().len(), saves);
                }
                let now_master = crate::master::master_edit(&project).unwrap();
                prop_assert_eq!(now_master, (master != gone).then(|| master.clone()));
                prop_assert!(delete_edit(&project, &gone).is_err(), "deleted twice");
                create_edit(&project, &gone).unwrap();
                let project = project_now();
                prop_assert_eq!(working_versions(&project, &gone).unwrap(), Vec::<String>::new());
                prop_assert_eq!(save_working(&project, &gone, &working(), None, "").unwrap(), "v0001");
            }
        }
    }
}
