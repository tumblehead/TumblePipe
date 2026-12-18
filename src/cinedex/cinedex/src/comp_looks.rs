//! A take's **comp looks** (t-da6cf8ad): the Copernicus slap comps husk
//! applied to a farm render, shown in a clip's Details… so review knows
//! which looks are baked into the frames. The beauty on disk is already
//! the comped one (husk overwrites what a slap comp outputs), so it can
//! not be told by looking.
//!
//! A render version's `context.json` records them, in the order husk ran
//! them (`slap_comps`, written by the farm's render pipeline,
//! `tumblepipe.pipe.slap_comp.Published.applied`): a shared look by its
//! name and the version copied into the shot's stack, a block of the
//! shot's (or asset's) own by the stack's version, each with the node it
//! was published from. `[]` says the render applied none. A render made
//! before renders recorded it says nothing, and then no row is shown.
//!
//! A denoised or comped version's `context.json` records instead what it
//! read (`reads`), so the looks are those of the render it came from, a
//! few versions back at most. "Comp looks" is the word people read; it is
//! not Cinedex's *slapcomp* layer (the oiiotool stack of a shot's
//! channels). That layer's version reads nothing, so it carries a copy of
//! its renders' `slap_comps` instead (t-1015f6e2: a `reads` would make
//! cleanup keep a kept slapcomp's renders); one made before that shows no
//! row.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// The Details row's label.
pub(crate) const LABEL: &str = "Comp looks";

/// What the row says for a render that applied none.
pub(crate) const NONE: &str = "None";

/// One comp look husk applied: a shared one's name (None for a block of
/// the entity's own), the version, and the name of the node it was
/// published from ("" when not recorded).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    pub shared: Option<String>,
    pub version: String,
    pub block: String,
}

/// The comp looks a version's `context.json` records, in the order they
/// were applied; None when it records none (not a render, or one made
/// before renders recorded them).
pub(crate) fn from_context(context: &Value) -> Option<Vec<Look>> {
    let entries = context.get("slap_comps")?.as_array()?;
    Some(entries.iter().filter_map(look).collect())
}

fn look(entry: &Value) -> Option<Look> {
    let text = |key: &str| entry.get(key).and_then(Value::as_str).map(str::trim).unwrap_or_default().to_owned();
    let shared = match entry.get("kind").and_then(Value::as_str).unwrap_or("own") {
        "shared" => Some(text("name")).filter(|n| !n.is_empty()).or_else(|| Some("?".into())),
        "own" => None,
        _ => return None,
    };
    let source = text("source");
    let block = source.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_owned();
    Some(Look { shared, version: text("version"), block })
}

/// The row's value: each look in the order applied, "warmgrade v0003,
/// own look v0007 (slapcomp_end1)"; "None" for a render that applied
/// none.
pub(crate) fn words(looks: &[Look]) -> String {
    if looks.is_empty() {
        return NONE.to_owned();
    }
    let one = |look: &Look| {
        let mut words = match &look.shared {
            Some(name) => name.clone(),
            None => "own look".to_owned(),
        };
        if !look.version.is_empty() {
            words = format!("{words} {}", look.version);
        }
        if look.shared.is_none() && !look.block.is_empty() {
            words = format!("{words} ({})", look.block);
        }
        words
    };
    looks.iter().map(one).collect::<Vec<_>>().join(", ")
}

/// How many versions back a denoised or comped version's looks are looked
/// for: a comp of a denoise of a render is two.
const READS_BACK: usize = 3;

/// The comp looks of the version whose frames are in `folder` (its AOV
/// folder, or the version folder itself), or of the render it read; None
/// when none says. The folders are `<shot>/<department>/<channel>/<version>`.
/// Reads the file server: run off the UI thread.
pub fn read(folder: &Path) -> Option<Vec<Look>> {
    let marker = |dir: &Path| dir.join(th_pipe::io::VERSION_MARKER);
    let mut version: PathBuf = match marker(folder).is_file() {
        true => folder.to_path_buf(),
        false => folder.parent()?.to_path_buf(),
    };
    for _ in 0..READS_BACK {
        let context = th_pipe::io::load_json(&marker(&version)).ok()?;
        if let Some(looks) = from_context(&context) {
            return Some(looks);
        }
        version = read_version(&version, &context)?;
    }
    None
}

/// The version folder `context`'s `reads` names: the one of the version's
/// own channel, else the first.
fn read_version(version: &Path, context: &Value) -> Option<PathBuf> {
    let reads = context.get("reads")?.as_object()?;
    let channel = version.parent()?;
    let shot = channel.parent()?.parent()?;
    let channel_name = channel.file_name()?.to_str()?;
    let (read_channel, read) = reads.get_key_value(channel_name).or_else(|| reads.iter().next())?;
    let department = read.get("department")?.as_str()?;
    let read_version = read.get("version")?.as_str()?;
    Some(shot.join(department).join(read_channel).join(read_version))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use serde_json::json;

    fn own(version: &str, block: &str) -> Look {
        Look { shared: None, version: version.into(), block: block.into() }
    }

    fn shared(name: &str, version: &str) -> Look {
        Look { shared: Some(name.into()), version: version.into(), block: "import1".into() }
    }

    /// The record as the render pipeline writes it reads back in order; a
    /// context without one is no row, an empty one is "None".
    #[test]
    fn a_render_says_its_looks_in_order() {
        let context = json!({
            "entity": "entity:/shots/010/sh010",
            "slap_comps": [
                {"kind": "shared", "name": "warmgrade", "version": "v0003", "source": "/stage/copnet1/import1"},
                {"kind": "own", "version": "v0007", "source": "/stage/copnet1/slapcomp_end1"},
            ],
        });
        let looks = from_context(&context).unwrap();
        assert_eq!(looks, [shared("warmgrade", "v0003"), own("v0007", "slapcomp_end1")]);
        assert_eq!(words(&looks), "warmgrade v0003, own look v0007 (slapcomp_end1)");
        assert_eq!(from_context(&json!({"slap_comps": []})), Some(vec![]));
        assert_eq!(words(&[]), "None");
        assert_eq!(from_context(&json!({"entity": "entity:/shots/010/sh010"})), None, "made before the record");
        assert_eq!(from_context(&json!({"slap_comps": "warmgrade"})), None);
        // An entry of a kind this Cinedex does not know is left out, not guessed.
        let odd = json!({"slap_comps": [{"kind": "library", "name": "x"}, {"kind": "own", "version": "v0002"}]});
        assert_eq!(words(&from_context(&odd).unwrap()), "own look v0002");
    }

    fn write_context(version: &Path, context: Value) {
        std::fs::create_dir_all(version).unwrap();
        std::fs::write(version.join("context.json"), context.to_string()).unwrap();
    }

    /// A render's looks are read beside its frames; a denoise of it and a
    /// comp of that say the render's, through `reads`; the slapcomp layer
    /// says its own copy, held beside its frames; a version from before
    /// the record says none.
    #[test]
    fn looks_are_read_from_the_render_the_frames_came_from() {
        let dir = tempfile::tempdir().unwrap();
        let shot = dir.path().join("sh010");
        let version = |department: &str, channel: &str, v: &str| shot.join(department).join(channel).join(v);
        let record = json!([{"kind": "shared", "name": "warmgrade", "version": "v0003", "source": "/c/import1"}]);
        write_context(&version("render", "default", "v0002"), json!({"slap_comps": record}));
        let want = Some(vec![shared("warmgrade", "v0003")]);
        let render_aov = version("render", "default", "v0002").join("beauty");
        assert_eq!(read(&render_aov), want, "an AOV folder's version");
        assert_eq!(read(&version("render", "default", "v0002")), want, "the version folder itself");
        let reads = |department: &str| json!({"reads": {"default": {"department": department, "version": "v0002"}}});
        write_context(&version("denoise", "default", "v0002"), reads("render"));
        assert_eq!(read(&version("denoise", "default", "v0002").join("beauty")), want);
        write_context(&version("composite", "default", "v0001"), reads("denoise"));
        assert_eq!(read(&version("composite", "default", "v0001").join("beauty")), want);
        // A comp layer of its own name reads the render's first channel.
        let layer = version("composite", "fg_grade", "v0001");
        write_context(&layer, reads("render"));
        assert_eq!(read(&layer), want);
        // The slapcomp layer's frames sit in its version folder, beside
        // its copy of the renders' record; an older one recorded nothing,
        // as did an old render.
        write_context(&version("render", "slapcomp", "v0003"), json!({"slap_comps": record}));
        assert_eq!(read(&version("render", "slapcomp", "v0003")), want);
        write_context(&version("render", "slapcomp", "v0002"), json!({"entity": "entity:/shots/010/sh010"}));
        assert_eq!(read(&version("render", "slapcomp", "v0002")), None);
        write_context(&version("render", "default", "v0001"), json!({"entity": "entity:/shots/010/sh010"}));
        assert_eq!(read(&version("render", "default", "v0001").join("beauty")), None);
        // A render with no looks on says so.
        write_context(&version("render", "default", "v0003"), json!({"slap_comps": []}));
        assert_eq!(read(&version("render", "default", "v0003").join("beauty")), Some(vec![]));
        // Reads that loop end after a few steps.
        write_context(
            &version("denoise", "default", "v0009"),
            json!({"reads": {"default": {"department": "denoise", "version": "v0009"}}}),
        );
        assert_eq!(read(&version("denoise", "default", "v0009")), None);
        assert_eq!(read(&dir.path().join("nowhere").join("beauty")), None);
    }

    proptest! {
        /// Every look recorded is named once, in the order applied, and a
        /// shared one by its name and version.
        #[test]
        fn every_look_is_said_in_order(
            entries in prop::collection::vec((any::<bool>(), "[a-z]{1,8}", "v[0-9]{4}", "[a-z_0-9]{0,10}"), 0..6),
        ) {
            let record: Vec<Value> = entries.iter().map(|(is_shared, name, version, block)| match is_shared {
                true => json!({"kind": "shared", "name": name, "version": version, "source": format!("/stage/cop/{block}")}),
                false => json!({"kind": "own", "version": version, "source": format!("/stage/cop/{block}")}),
            }).collect();
            let looks = from_context(&json!({"slap_comps": record})).unwrap();
            prop_assert_eq!(looks.len(), entries.len());
            let said = words(&looks);
            prop_assert!(!said.is_empty());
            prop_assert_eq!(said == NONE, entries.is_empty());
            let mut at = 0;
            for ((is_shared, name, version, _), look) in entries.iter().zip(&looks) {
                let one = if *is_shared { format!("{name} {version}") } else { format!("own look {version}") };
                prop_assert_eq!(look.shared.is_some(), *is_shared);
                let found = said[at..].find(&one);
                prop_assert!(found.is_some(), "{} not in {} after {}", one, said, at);
                at += found.unwrap() + one.len();
            }
        }
    }
}
