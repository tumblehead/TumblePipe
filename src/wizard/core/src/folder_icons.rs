//! Windows folder icons on a project's top folders (#124).
//!
//! Remy asked for the project's top folders to carry system icons in
//! Explorer, as on a past project: a gear on `_config`, a cube on `assets`, a
//! film strip on `shots`, and so on. Explorer reads a folder's icon from a
//! `desktop.ini` inside it:
//!
//! ```ini
//! [.ShellClassInfo]
//! IconResource=%SystemRoot%\System32\shell32.dll,314
//! ```
//!
//! and only when the folder has the System (or ReadOnly) attribute; the file
//! itself is kept Hidden + System so it stays out of sight. The icons are
//! Windows' own (shell32.dll, imageres.dll), so nothing ships with the
//! package.
//!
//! Rules:
//!
//! * Windows only. Elsewhere [`apply`] touches nothing.
//! * Only folders that exist get an icon; none is ever created here.
//! * A `desktop.ini` this code did not write (no [`MARKER`] line) is the
//!   user's and is kept as it is. Writing your own (even an empty one) is how
//!   a folder opts out.
//! * Idempotent: a second run writes nothing and changes no attribute.
//! * Never fatal: each folder's failure is reported in its [`Outcome`] and
//!   the next folder is tried. The callers (`tt_setup` after a scaffold,
//!   `tt_prepare` on every launch) only log it.
//!
//! The folder gets System rather than ReadOnly: Explorer accepts either, and
//! a read-only folder cannot be removed with `RemoveDirectory` and passes
//! its bit on to some copy tools.

use std::io;
use std::path::Path;

/// The comment line that marks a `desktop.ini` as written by TumblePipe.
/// Without it the file is the user's and is never touched.
pub const MARKER: &str = "; TumblePipe folder icon. Remove this line to keep your own changes to this file.";

/// The `desktop.ini` file name Explorer reads.
pub const DESKTOP_INI: &str = "desktop.ini";

pub const FILE_ATTRIBUTE_READONLY: u32 = 0x1;
pub const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
pub const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
pub const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;

/// A system icon: a DLL under `%SystemRoot%\System32` and the icon's index in
/// it (as Explorer's Change Icon dialog numbers them).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Icon {
    pub dll: &'static str,
    pub index: u32,
}

/// Each top folder a project may have, and its icon. Checked by eye on
/// Windows 11 against Remy's screenshot (2026-11-30).
pub const FOLDER_ICONS: [(&str, Icon); 12] = [
    ("_config", Icon { dll: "shell32.dll", index: 314 }),   // gear
    ("assets", Icon { dll: "imageres.dll", index: 187 }),   // cube (3D Objects)
    ("delivery", Icon { dll: "shell32.dll", index: 294 }),  // green check
    ("edit", Icon { dll: "shell32.dll", index: 129 }),      // video
    ("export", Icon { dll: "shell32.dll", index: 264 }),    // share arrow
    ("groups", Icon { dll: "shell32.dll", index: 298 }),    // folder tree
    ("library", Icon { dll: "shell32.dll", index: 122 }),   // download arrow
    ("otls", Icon { dll: "shell32.dll", index: 12 }),       // chip
    ("recipes", Icon { dll: "shell32.dll", index: 260 }),   // clipboard
    ("resources", Icon { dll: "shell32.dll", index: 265 }), // box
    ("shots", Icon { dll: "shell32.dll", index: 115 }),     // film strip
    ("temp", Icon { dll: "shell32.dll", index: 316 }),      // folder with clock
];

/// The `desktop.ini` text for `icon`: the marker, then the one section
/// Explorer reads. CRLF, as Windows writes INI files.
pub fn desktop_ini_text(icon: Icon) -> String {
    format!("{MARKER}\r\n[.ShellClassInfo]\r\nIconResource=%SystemRoot%\\System32\\{},{}\r\n", icon.dll, icon.index)
}

/// Whether `bytes` (a `desktop.ini`'s content) was written by this module.
pub fn is_ours(bytes: &[u8]) -> bool {
    String::from_utf8_lossy(bytes).lines().any(|line| line.trim_end() == MARKER)
}

/// File attributes, behind a trait so the properties can run anywhere and
/// count every call. [`apply`] uses the real Win32 calls.
pub trait Attributes {
    /// The path's attributes; `None` when they cannot be read.
    fn get(&self, path: &Path) -> Option<u32>;
    fn set(&mut self, path: &Path, attributes: u32) -> io::Result<()>;
}

/// What happened to one folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The `desktop.ini` or an attribute was written.
    Written,
    /// Already as wanted: nothing written.
    Unchanged,
    /// The folder holds a `desktop.ini` of its own, kept as it is.
    KeptUsers,
    /// Something failed; the reason. The other folders were still done.
    Failed(String),
}

/// Give every existing top folder of `project` its icon, on Windows. Returns
/// each folder visited with its outcome (nothing elsewhere).
pub fn apply(project: &Path) -> Vec<(&'static str, Outcome)> {
    apply_for(project, cfg!(windows), &mut SystemAttributes)
}

/// [`apply`] with the platform and the attribute calls given.
pub fn apply_for(project: &Path, windows: bool, attributes: &mut dyn Attributes) -> Vec<(&'static str, Outcome)> {
    if !windows {
        return Vec::new();
    }
    FOLDER_ICONS
        .iter()
        .filter(|(name, _)| project.join(name).is_dir())
        .map(|(name, icon)| {
            let outcome = apply_folder(&project.join(name), *icon, attributes).unwrap_or_else(Outcome::Failed);
            (*name, outcome)
        })
        .collect()
}

fn apply_folder(folder: &Path, icon: Icon, attributes: &mut dyn Attributes) -> Result<Outcome, String> {
    let ini = folder.join(DESKTOP_INI);
    let want = desktop_ini_text(icon);
    let mut written = false;
    match std::fs::read(&ini) {
        Ok(bytes) if !is_ours(&bytes) => return Ok(Outcome::KeptUsers),
        Ok(bytes) if bytes == want.as_bytes() => {}
        Ok(_) => {
            // Ours, from an older table: a Hidden + System file cannot be
            // replaced in place on Windows, so clear its attributes first.
            attributes.set(&ini, FILE_ATTRIBUTE_NORMAL).map_err(|e| format!("could not clear {}'s attributes: {e}", ini.display()))?;
            std::fs::write(&ini, &want).map_err(|e| format!("could not write {}: {e}", ini.display()))?;
            written = true;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            std::fs::write(&ini, &want).map_err(|e| format!("could not write {}: {e}", ini.display()))?;
            written = true;
        }
        Err(e) => return Err(format!("could not read {}: {e}", ini.display())),
    }
    written |= ensure_attributes(&ini, FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM, attributes)?;
    written |= ensure_attributes(folder, FILE_ATTRIBUTE_SYSTEM, attributes)?;
    Ok(if written { Outcome::Written } else { Outcome::Unchanged })
}

/// Add `wanted` to `path`'s attributes when any is missing, keeping the
/// others. True when something was set.
fn ensure_attributes(path: &Path, wanted: u32, attributes: &mut dyn Attributes) -> Result<bool, String> {
    let current = attributes.get(path).ok_or_else(|| format!("could not read {}'s attributes", path.display()))?;
    if current & wanted == wanted {
        return Ok(false);
    }
    // NORMAL is only valid alone.
    let next = (current & !FILE_ATTRIBUTE_NORMAL) | wanted;
    attributes.set(path, next).map_err(|e| format!("could not set {}'s attributes: {e}", path.display()))?;
    Ok(true)
}

/// The real attribute calls: Win32 on Windows, nothing elsewhere (where
/// [`apply`] never reaches them).
pub struct SystemAttributes;

#[cfg(windows)]
mod win32 {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    pub const INVALID_FILE_ATTRIBUTES: u32 = u32::MAX;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetFileAttributesW(name: *const u16) -> u32;
        fn SetFileAttributesW(name: *const u16, attributes: u32) -> i32;
    }

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn get(path: &Path) -> u32 {
        let name = wide(path);
        // SAFETY: `name` is a NUL-terminated UTF-16 string that outlives the call.
        unsafe { GetFileAttributesW(name.as_ptr()) }
    }

    pub fn set(path: &Path, attributes: u32) -> bool {
        let name = wide(path);
        // SAFETY: as above.
        unsafe { SetFileAttributesW(name.as_ptr(), attributes) != 0 }
    }
}

impl Attributes for SystemAttributes {
    #[cfg(windows)]
    fn get(&self, path: &Path) -> Option<u32> {
        let attributes = win32::get(path);
        (attributes != win32::INVALID_FILE_ATTRIBUTES).then_some(attributes)
    }

    #[cfg(windows)]
    fn set(&mut self, path: &Path, attributes: u32) -> io::Result<()> {
        if win32::set(path, attributes) {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    #[cfg(not(windows))]
    fn get(&self, _path: &Path) -> Option<u32> {
        None
    }

    #[cfg(not(windows))]
    fn set(&mut self, _path: &Path, _attributes: u32) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "file attributes are a Windows thing"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    /// Attributes kept in a map (a path starts NORMAL), every set counted.
    #[derive(Default)]
    struct FakeAttributes {
        map: BTreeMap<PathBuf, u32>,
        sets: usize,
    }

    impl Attributes for FakeAttributes {
        fn get(&self, path: &Path) -> Option<u32> {
            path.exists().then(|| *self.map.get(path).unwrap_or(&FILE_ATTRIBUTE_NORMAL))
        }
        fn set(&mut self, path: &Path, attributes: u32) -> io::Result<()> {
            self.sets += 1;
            self.map.insert(path.to_path_buf(), attributes);
            Ok(())
        }
    }

    /// Everything under `root`: relative path -> file bytes (None for a dir).
    fn snapshot(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
        let mut out = BTreeMap::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = entry.path();
                let rel = path.strip_prefix(root).unwrap().to_path_buf();
                if path.is_dir() {
                    out.insert(rel, None);
                    stack.push(path);
                } else {
                    out.insert(rel, Some(std::fs::read(&path).unwrap()));
                }
            }
        }
        out
    }

    fn icon_of(name: &str) -> Icon {
        FOLDER_ICONS.iter().find(|(n, _)| *n == name).unwrap().1
    }

    /// A project with the top folders `present` picks (one bit per entry of
    /// FOLDER_ICONS), each holding a file so a folder is never empty.
    fn project(present: u16) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (i, (name, _)) in FOLDER_ICONS.iter().enumerate() {
            if present & (1 << i) != 0 {
                std::fs::create_dir_all(dir.path().join(name).join("CHAR")).unwrap();
            }
        }
        dir
    }

    fn present_names(present: u16) -> Vec<&'static str> {
        FOLDER_ICONS.iter().enumerate().filter(|(i, _)| present & (1 << i) != 0).map(|(_, (n, _))| *n).collect()
    }

    #[test]
    fn every_top_folder_has_its_own_icon_and_a_known_dll() {
        let names: Vec<_> = FOLDER_ICONS.iter().map(|(n, _)| *n).collect();
        assert_eq!(
            names,
            ["_config", "assets", "delivery", "edit", "export", "groups", "library", "otls", "recipes", "resources", "shots", "temp"]
        );
        for (_, icon) in FOLDER_ICONS {
            assert!(["shell32.dll", "imageres.dll"].contains(&icon.dll));
        }
        let mut icons: Vec<_> = FOLDER_ICONS.iter().map(|(_, i)| (i.dll, i.index)).collect();
        icons.sort();
        icons.dedup();
        assert_eq!(icons.len(), FOLDER_ICONS.len(), "two folders share an icon");
    }

    proptest! {
        #[test]
        fn the_text_is_a_valid_shell_class_info_and_stable(index in 0u32..100_000, imageres in any::<bool>()) {
            let icon = Icon { dll: if imageres { "imageres.dll" } else { "shell32.dll" }, index };
            let text = desktop_ini_text(icon);
            prop_assert_eq!(&text, &desktop_ini_text(icon));
            prop_assert!(text.is_ascii());
            prop_assert!(is_ours(text.as_bytes()));
            let lines: Vec<&str> = text.split("\r\n").collect();
            prop_assert_eq!(lines.len(), 4);
            prop_assert_eq!(lines[3], "");
            // Every line is a comment, a section or a key=value pair, and
            // IconResource sits in [.ShellClassInfo].
            prop_assert!(lines[0].starts_with(';'));
            prop_assert_eq!(lines[1], "[.ShellClassInfo]");
            let (key, value) = lines[2].split_once('=').unwrap();
            prop_assert_eq!(key, "IconResource");
            let (file, number) = value.rsplit_once(',').unwrap();
            prop_assert_eq!(file, format!("%SystemRoot%\\System32\\{}", icon.dll));
            prop_assert_eq!(number.parse::<u32>().unwrap(), index);
        }

        #[test]
        fn each_existing_folder_gets_its_icon_and_attributes(present in 0u16..(1 << 12)) {
            let dir = project(present);
            let mut attrs = FakeAttributes::default();
            let report = apply_for(dir.path(), true, &mut attrs);
            let names = present_names(present);
            prop_assert_eq!(report.iter().map(|(n, _)| *n).collect::<Vec<_>>(), names.clone());
            for (name, outcome) in &report {
                prop_assert_eq!(outcome, &Outcome::Written);
                let folder = dir.path().join(name);
                let ini = folder.join(DESKTOP_INI);
                prop_assert_eq!(std::fs::read(&ini).unwrap(), desktop_ini_text(icon_of(name)).into_bytes());
                let ini_attrs = attrs.get(&ini).unwrap();
                prop_assert_eq!(ini_attrs & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM), FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM);
                prop_assert_eq!(attrs.get(&folder).unwrap() & FILE_ATTRIBUTE_SYSTEM, FILE_ATTRIBUTE_SYSTEM);
                prop_assert_eq!(attrs.get(&folder).unwrap() & FILE_ATTRIBUTE_READONLY, 0);
            }
            // No folder is made, and nothing outside the top folders' own
            // desktop.ini is written.
            for (i, (name, _)) in FOLDER_ICONS.iter().enumerate() {
                prop_assert_eq!(dir.path().join(name).exists(), present & (1 << i) != 0);
            }
            let written: Vec<PathBuf> = snapshot(dir.path()).into_iter().filter_map(|(p, c)| c.map(|_| p)).collect();
            let expected: Vec<PathBuf> = {
                let mut e: Vec<PathBuf> = names.iter().map(|n| Path::new(n).join(DESKTOP_INI)).collect();
                e.sort();
                e
            };
            prop_assert_eq!(written, expected);
        }

        #[test]
        fn applying_twice_changes_nothing(present in 0u16..(1 << 12)) {
            let dir = project(present);
            let mut attrs = FakeAttributes::default();
            apply_for(dir.path(), true, &mut attrs);
            let files = snapshot(dir.path());
            let map = attrs.map.clone();
            let sets = attrs.sets;
            let again = apply_for(dir.path(), true, &mut attrs);
            prop_assert!(again.iter().all(|(_, o)| *o == Outcome::Unchanged), "{:?}", again);
            prop_assert_eq!(snapshot(dir.path()), files);
            prop_assert_eq!(&attrs.map, &map);
            prop_assert_eq!(attrs.sets, sets);
        }

        #[test]
        fn a_users_own_desktop_ini_is_kept(
            present in 1u16..(1 << 12),
            text in "[ -~\r\n]{0,120}",
            pick in any::<prop::sample::Index>(),
        ) {
            prop_assume!(!is_ours(text.as_bytes()));
            let dir = project(present);
            let names = present_names(present);
            let users = names[pick.index(names.len())];
            let ini = dir.path().join(users).join(DESKTOP_INI);
            std::fs::write(&ini, &text).unwrap();
            let mut attrs = FakeAttributes::default();
            attrs.map.insert(ini.clone(), FILE_ATTRIBUTE_READONLY);
            let folder_before = attrs.get(&dir.path().join(users));
            for _ in 0..2 {
                let report = apply_for(dir.path(), true, &mut attrs);
                let outcome = &report.iter().find(|(n, _)| *n == users).unwrap().1;
                prop_assert_eq!(outcome, &Outcome::KeptUsers);
                prop_assert_eq!(std::fs::read(&ini).unwrap(), text.as_bytes().to_vec());
                prop_assert_eq!(attrs.get(&ini), Some(FILE_ATTRIBUTE_READONLY));
                prop_assert_eq!(attrs.get(&dir.path().join(users)), folder_before);
            }
        }

        #[test]
        fn an_older_icon_of_ours_is_replaced(present in 1u16..(1 << 12), old in 0u32..1000, pick in any::<prop::sample::Index>()) {
            let dir = project(present);
            let names = present_names(present);
            let name = names[pick.index(names.len())];
            let want = icon_of(name);
            prop_assume!(old != want.index);
            let ini = dir.path().join(name).join(DESKTOP_INI);
            std::fs::write(&ini, desktop_ini_text(Icon { dll: want.dll, index: old })).unwrap();
            let mut attrs = FakeAttributes::default();
            let report = apply_for(dir.path(), true, &mut attrs);
            prop_assert_eq!(&report.iter().find(|(n, _)| *n == name).unwrap().1, &Outcome::Written);
            prop_assert_eq!(std::fs::read(&ini).unwrap(), desktop_ini_text(want).into_bytes());
        }

        #[test]
        fn elsewhere_than_windows_nothing_is_touched(present in 0u16..(1 << 12)) {
            let dir = project(present);
            let before = snapshot(dir.path());
            let mut attrs = FakeAttributes::default();
            prop_assert!(apply_for(dir.path(), false, &mut attrs).is_empty());
            prop_assert_eq!(snapshot(dir.path()), before);
            prop_assert_eq!(attrs.sets, 0);
        }
    }

    /// A failing folder is reported and the others are still done.
    #[test]
    fn one_failure_never_stops_the_others() {
        struct Refusing(FakeAttributes, PathBuf);
        impl Attributes for Refusing {
            fn get(&self, path: &Path) -> Option<u32> {
                self.0.get(path)
            }
            fn set(&mut self, path: &Path, attributes: u32) -> io::Result<()> {
                if path == self.1 {
                    return Err(io::Error::new(io::ErrorKind::PermissionDenied, "refused"));
                }
                self.0.set(path, attributes)
            }
        }
        let dir = project((1 << 12) - 1);
        let refused = dir.path().join("export");
        let mut attrs = Refusing(FakeAttributes::default(), refused);
        let report = apply_for(dir.path(), true, &mut attrs);
        assert_eq!(report.len(), 12);
        for (name, outcome) in report {
            if name == "export" {
                assert!(matches!(outcome, Outcome::Failed(ref why) if why.contains("refused")), "{outcome:?}");
            } else {
                assert_eq!(outcome, Outcome::Written, "{name}");
            }
        }
    }

    /// The real Win32 calls on a temp folder: the attributes Explorer needs
    /// are set, a second run is quiet, and an older file of ours (Hidden +
    /// System, which Windows will not overwrite as is) is replaced.
    #[cfg(windows)]
    #[test]
    fn the_real_attributes_are_set_and_a_rerun_is_quiet() {
        let dir = project(0b1); // _config
        let folder = dir.path().join("_config");
        let ini = folder.join(DESKTOP_INI);
        let mut attrs = SystemAttributes;
        assert_eq!(apply(dir.path()), vec![("_config", Outcome::Written)]);
        let ini_attrs = attrs.get(&ini).unwrap();
        assert_eq!(ini_attrs & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM), FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM);
        assert_ne!(attrs.get(&folder).unwrap() & FILE_ATTRIBUTE_SYSTEM, 0);
        assert_eq!(apply(dir.path()), vec![("_config", Outcome::Unchanged)]);

        attrs.set(&ini, FILE_ATTRIBUTE_NORMAL).unwrap();
        std::fs::write(&ini, desktop_ini_text(Icon { dll: "shell32.dll", index: 1 })).unwrap();
        attrs.set(&ini, FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM).unwrap();
        assert_eq!(apply(dir.path()), vec![("_config", Outcome::Written)]);
        assert_eq!(std::fs::read(&ini).unwrap(), desktop_ini_text(icon_of("_config")).into_bytes());

        // Leave nothing the temp dir's removal would trip on.
        attrs.set(&ini, FILE_ATTRIBUTE_NORMAL).unwrap();
        attrs.set(&folder, FILE_ATTRIBUTE_NORMAL).unwrap();
    }
}
