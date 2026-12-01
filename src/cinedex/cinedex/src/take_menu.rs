//! A shot's takes, for its clip's right-click menu: three submenus, each one
//! choice given the other two. **Source** picks playblast or render,
//! **Department** the department (and layer) of that source, **Version** a
//! version of that department. The menu only lists what is there for the
//! take shown. Only a Version row pins: a source or
//! department row follows that stream's newest version, so a new playblast
//! or render shows up by itself (docs/asset-browser/play-shots.md).
//! A fourth, **Layer** (#58), sets only the rule's render layer, Best
//! available by default; the clip's name says which layer plays and how
//! many others there are ([`layer_note`]).

use th_edit::document::{Rule, TakeKind, Version, VersionRule};
use th_pipe::unfinished::Unfinished;
use th_playlist::{Kind, Stream, Take};

/// A take as the menu groups it: a playblast still rendering (#114), its
/// frames played as a live playblast's are, is a version of the
/// department's playblasts like any movie.
trait MenuTake {
    fn menu_kind(&self) -> Kind;
    fn menu_stream(&self) -> Stream<'_>;
}

impl MenuTake for Take {
    fn menu_kind(&self) -> Kind {
        match self.kind() {
            Kind::Live => Kind::Movie,
            kind => kind,
        }
    }

    fn menu_stream(&self) -> Stream<'_> {
        (self.menu_kind(), &self.department, self.layer())
    }
}

/// What a Version row does: pin a take of the shot's, or pin the version
/// still rendering (#114), which no take is until it is finished.
#[derive(Debug, Clone, PartialEq)]
pub enum VersionPick {
    Take(usize),
    Rendering(Rule),
}

/// The rule that pins `coming`: its department, kind, layer (a render's)
/// and version. None for a version not named as one.
pub fn rendering_rule(coming: &Unfinished) -> Option<Rule> {
    Some(Rule {
        department: Some(coming.department.clone()),
        kind: Some(if coming.playblast { TakeKind::Playblast } else { TakeKind::Render }),
        layer: (!coming.playblast).then(|| coming.layer.clone()),
        version: VersionRule::Pinned(Version::try_from(coming.version.clone()).ok()?),
    })
}

/// The Version submenu with the version still rendering among its rows
/// (#114). `rows` are [`submenus`]' Version rows (none when the clip shows
/// no take); `coming` the render the shot waits for; `playing` its take
/// among `takes` when the clip pins and plays it. The coming version is
/// offered in the Preview panel's words (`v0002 · 73 of 120 frames`),
/// ticked when it plays, in version order: when it is of the stream shown
/// (or nothing is), and no finished take is that version (then it is done,
/// and the take's own row is the one).
pub fn version_rows(
    takes: &[Take],
    shown: Option<usize>,
    rows: Vec<(usize, String)>,
    coming: Option<&Unfinished>,
    playing: Option<usize>,
) -> Vec<(VersionPick, String)> {
    let mut out: Vec<(VersionPick, String)> = rows.into_iter().map(|(t, label)| (VersionPick::Take(t), label)).collect();
    let Some((coming, rule)) = coming.and_then(|c| Some((c, rendering_rule(c)?))) else { return out };
    let of_it =
        |t: &Take| Some(th_edit::takes::kind_of(t)) == rule.kind && t.department == coming.department && t.layer() == rule.layer.as_deref();
    if shown.and_then(|s| takes.get(s)).is_some_and(|t| !of_it(t)) {
        return out;
    }
    let finished = (0..takes.len()).any(|i| Some(i) != playing && of_it(&takes[i]) && takes[i].version == coming.version);
    if finished {
        return out;
    }
    let label = marked_row(&coming.version_row().label(), playing.is_some() && shown == playing);
    if let Some(row) = playing.and_then(|p| out.iter_mut().find(|(pick, _)| *pick == VersionPick::Take(p))) {
        row.1 = label;
        return out;
    }
    let key = th_pipe::naming::version_key(&coming.version);
    let at = out
        .iter()
        .position(|(pick, _)| match pick {
            VersionPick::Take(t) => takes.get(*t).is_some_and(|t| th_pipe::naming::version_key(&t.version) < key),
            VersionPick::Rendering(_) => false,
        })
        .unwrap_or(out.len());
    out.insert(at, (VersionPick::Rendering(rule), label));
    out
}

/// One of the take menu's submenus: its label, its rows, each a take (by
/// index) and the row's label, and whether choosing a row pins its version.
#[derive(Debug, PartialEq, Eq)]
pub struct Submenu {
    pub label: String,
    pub rows: Vec<(usize, String)>,
    pub pins: bool,
}

/// The rule a clip gets for the take menu's choice: `None` is Best
/// available; a take gives its department, kind and layer, and its version
/// only when `pin` (a Version row, on the clicked clip's own shot), else
/// the newest.
pub fn rule(picked: Option<&Take>, pin: bool) -> Rule {
    match picked {
        None => Rule::best(),
        Some(t) => Rule {
            department: Some(t.department.clone()),
            kind: Some(th_edit::takes::kind_of(t)),
            layer: t.layer().map(str::to_owned),
            version: match pin {
                true => Version::try_from(t.version.clone()).map(VersionRule::Pinned).unwrap_or(VersionRule::Latest),
                false => VersionRule::Latest,
            },
        },
    }
}

/// The mark before the row of what is shown: the tick the menu bar puts
/// before its current row (View > Show). Up to 1.112.0 it was a "(shown)"
/// after the label.
const SHOWN: &str = "\u{2713} ";

/// `label` as a menu row: ticked when it is the one shown.
pub(crate) fn marked_row(label: &str, shown: bool) -> String {
    if shown { format!("{SHOWN}{label}") } else { label.to_owned() }
}

/// Whether a row's label is ticked, and the label without the tick: what
/// the tests and an agent listing read a row by.
#[cfg(test)]
pub fn unmarked(label: &str) -> (bool, &str) {
    match label.strip_prefix(SHOWN) {
        Some(plain) => (true, plain),
        None => (false, label),
    }
}

/// What a Version row adds after the version: a Frame List render's (#84)
/// or a check render's (Farm Submit's Check render), neither ever published, each
/// picked here by hand only.
fn version_note(take: &Take) -> &'static str {
    match (take.multi_range, take.check) {
        (true, _) => " \u{b7} frame list",
        (false, true) => " \u{b7} check",
        (false, false) => "",
    }
}

/// The menu's submenus for `takes`, `shown` the take on screen. `of_kind` is the
/// take a switch to another kind shows, None when
/// the shot has none of it.
pub fn submenus(takes: &[Take], shown: usize, of_kind: impl Fn(Kind) -> Option<usize>) -> Vec<Submenu> {
    let Some(current) = takes.get(shown) else {
        return Vec::new();
    };

    let mut kinds: Vec<Kind> = Vec::new();
    for take in takes {
        if !kinds.contains(&take.menu_kind()) {
            kinds.push(take.menu_kind());
        }
    }
    let sources = kinds
        .into_iter()
        .filter_map(|kind| {
            let target = if kind == current.menu_kind() { Some(shown) } else { of_kind(kind) }?;
            Some((target, marked_row(kind_word(kind), kind == current.menu_kind())))
        })
        .collect();

    // The streams of the shown kind, in playlist order, each going to its
    // newest version.
    let mut streams: Vec<Stream> = Vec::new();
    for take in takes.iter().filter(|t| t.menu_kind() == current.menu_kind()) {
        if !streams.contains(&take.menu_stream()) {
            streams.push(take.menu_stream());
        }
    }
    let departments = streams
        .iter()
        .map(|&s| {
            let newest = (0..takes.len()).rev().find(|&t| takes[t].menu_stream() == s).expect("a stream has a take");
            let layers = streams.iter().filter(|o| o.1 == s.1).count();
            let name = match s.2 {
                Some(layer) if layers > 1 => format!("{} ({layer})", s.1),
                _ => s.1.to_owned(),
            };
            (newest, marked_row(&name, s == current.menu_stream()))
        })
        .collect();

    // The versions of the shown stream, newest first.
    let versions = (0..takes.len())
        .rev()
        .filter(|&t| takes[t].menu_stream() == current.menu_stream())
        .map(|t| (t, marked_row(&format!("{}{}", takes[t].version, version_note(&takes[t])), t == shown)))
        .collect();

    vec![
        Submenu { label: format!("Source: {}", kind_word(current.menu_kind())), rows: sources, pins: false },
        Submenu { label: format!("Department: {}", current.department), rows: departments, pins: false },
        Submenu { label: format!("Version: {}", current.version), rows: versions, pins: true },
    ]
}

/// The render layers the Layer submenu offers for the take `shown`, in
/// playlist order: every layer of a take of its kind, in the rule's
/// department when it names one, else in any department (best available
/// then finds the most downstream with the layer). A playblast's plain
/// movie has no layer and is not one; a stack is, as `layers`.
pub fn layers<'a>(takes: &'a [Take], shown: usize, rule: &Rule) -> Vec<&'a str> {
    let Some(current) = takes.get(shown) else {
        return Vec::new();
    };
    let mut layers: Vec<&str> = Vec::new();
    for take in takes {
        let in_scope = take.menu_kind() == current.menu_kind() && rule.department.as_ref().is_none_or(|d| &take.department == d);
        if let Some(layer) = take.layer().filter(|_| in_scope)
            && !layers.contains(&layer)
        {
            layers.push(layer);
        }
    }
    layers
}

/// A row of the Layer submenu: the layer it sets on the clip's rule (None,
/// Best available) and its label.
pub type LayerRow = (Option<String>, String);

/// The Layer submenu (#58) for a clip whose rule is `rule` and whose take
/// on screen is `shown`: its label (the layer chosen, else best available)
/// and its rows: Best available, then [`layers`], the one shown marked. A
/// layer chosen that no take fits yet (its render not complete) is listed
/// as not ready, and the label says so. None when the shot has no layer
/// to choose (only plain playblast movies).
pub fn layer_submenu(takes: &[Take], shown: usize, rule: &Rule) -> Option<(String, Vec<LayerRow>)> {
    let current = takes.get(shown)?;
    let offered = layers(takes, shown, rule);
    if offered.is_empty() && rule.layer.is_none() {
        return None;
    }
    let waiting = th_edit::takes::layer_falls_back(takes, rule);
    let label = match rule.layer.as_deref() {
        None => "Layer: best available".to_string(),
        Some(chosen) if waiting => format!("Layer: {chosen}{NOT_READY}"),
        Some(chosen) => format!("Layer: {chosen}"),
    };
    let mut rows: Vec<LayerRow> = vec![(None, "Best available".to_string())];
    for layer in &offered {
        rows.push((Some((*layer).to_string()), marked_row(layer, current.layer() == Some(layer))));
    }
    if let Some(chosen) = rule.layer.as_deref().filter(|c| !offered.contains(c)) {
        rows.push((Some(chosen.to_string()), format!("{chosen}{NOT_READY}")));
    }
    Some((label, rows))
}

/// The mark on a chosen layer no take fits yet.
const NOT_READY: &str = "  (not ready)";

/// `rule` with its layer set to `layer` (None: best available), the rest
/// kept: a Layer row changes only the layer.
pub fn with_layer(rule: &Rule, layer: Option<String>) -> Rule {
    Rule { layer, ..rule.clone() }
}

/// What a shot clip's name says after the shot (#58): the layer of the take
/// shown and how many other layers its Layer submenu offers (`chars (+2)`),
/// and a chosen layer it falls back from (`chars (+2) · default not
/// ready`). None for a take with no layer (a playblast's plain movie).
pub fn layer_note(takes: &[Take], shown: usize, rule: &Rule) -> Option<String> {
    let layer = takes.get(shown)?.layer()?;
    let others = layers(takes, shown, rule).into_iter().filter(|l| *l != layer).count();
    let mut note = match others {
        0 => layer.to_string(),
        n => format!("{layer} (+{n})"),
    };
    if let Some(chosen) = rule.layer.as_deref().filter(|_| th_edit::takes::layer_falls_back(takes, rule)) {
        note.push_str(&format!(" · {chosen} not ready"));
    }
    Some(note)
}

/// What a take key steps through (#47): the shown stream's versions (Page
/// Up / Page Down), the departments of the shown kind (with Ctrl), or
/// playblast and render (with Shift). Up to 1.113.0 these were the Up and
/// Down arrows, as in the old playlist player; Up plays now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TakeAxis {
    Version,
    Department,
    Source,
}

/// The take a take key moves to from `shown`, `delta` steps along `axis`,
/// and whether it pins: a version step pins that version (as a Version row
/// does); a department or source step follows that stream's newest (as
/// their rows do). Versions run oldest to newest, so +1 is newer;
/// departments and sources run in playlist order. None at either end, or
/// when there is nothing to step to. `of_kind` is as for [`submenus`].
pub fn step(takes: &[Take], shown: usize, axis: TakeAxis, delta: i8, of_kind: impl Fn(Kind) -> Option<usize>) -> Option<(usize, bool)> {
    let current = takes.get(shown)?;
    let neighbour = |len: usize, at: usize| at.checked_add_signed(isize::from(delta)).filter(|&j| j < len && j != at);
    match axis {
        TakeAxis::Version => {
            let same: Vec<usize> = (0..takes.len()).filter(|&t| takes[t].menu_stream() == current.menu_stream()).collect();
            let at = same.iter().position(|&t| t == shown)?;
            neighbour(same.len(), at).map(|j| (same[j], true))
        }
        TakeAxis::Department => {
            let mut streams: Vec<Stream> = Vec::new();
            for take in takes.iter().filter(|t| t.menu_kind() == current.menu_kind()) {
                if !streams.contains(&take.menu_stream()) {
                    streams.push(take.menu_stream());
                }
            }
            let at = streams.iter().position(|&s| s == current.menu_stream())?;
            let to = streams[neighbour(streams.len(), at)?];
            (0..takes.len()).rev().find(|&t| takes[t].menu_stream() == to).map(|t| (t, false))
        }
        TakeAxis::Source => {
            let mut kinds: Vec<Kind> = Vec::new();
            for take in takes {
                if !kinds.contains(&take.menu_kind()) {
                    kinds.push(take.menu_kind());
                }
            }
            let at = kinds.iter().position(|&k| k == current.menu_kind())?;
            of_kind(kinds[neighbour(kinds.len(), at)?]).map(|t| (t, false))
        }
    }
}

/// The word a menu uses for a take's kind.
pub fn kind_word(kind: Kind) -> &'static str {
    match kind {
        Kind::Movie => "Playblast",
        Kind::Exr => "Render",
        Kind::Live => "Live",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use th_playlist::{Frames, Media};

    /// A take of `kind`; a render is always of a layer, `layer` or "default".
    fn take(kind: Kind, department: &str, layer: Option<&str>, version: &str) -> Take {
        let media = match kind {
            Kind::Movie | Kind::Live => Media::Movie { path: String::new() },
            Kind::Exr => {
                let frames = Frames {
                    directory: String::new(),
                    prefix: String::new(),
                    suffix: String::new(),
                    padding: 4,
                    first: 1,
                    last: 1,
                    step: 1,
                };
                Media::Exr { layer: layer.unwrap_or("default").into(), frames }
            }
        };
        Take {
            label: format!("{department} {version}"),
            department: department.into(),
            version: version.into(),
            media,
            multi_range: false,
            check: false,
        }
    }

    /// The last take of a kind, as the player falls back to.
    fn last_of(takes: &[Take]) -> impl Fn(Kind) -> Option<usize> + '_ {
        |kind| (0..takes.len()).rev().find(|&t| takes[t].kind() == kind)
    }

    #[test]
    fn the_menu_offers_each_choice_given_the_other_two() {
        let takes = [
            take(Kind::Movie, "animation", None, "v0001"),
            take(Kind::Exr, "light", Some("default"), "v0003"),
            take(Kind::Movie, "animation", None, "v0002"),
            take(Kind::Exr, "light", Some("slapcomp"), "v0003"),
            take(Kind::Exr, "comp", Some("default"), "v0001"),
            take(Kind::Exr, "light", Some("default"), "v0004"),
        ];
        let t = |i: usize, s: &str| (i, s.to_string());
        let g = |s: &str, rows: Vec<(usize, String)>, pins| Submenu { label: s.into(), rows, pins };
        assert_eq!(
            submenus(&takes, 1, last_of(&takes)),
            vec![
                g("Source: Render", vec![t(2, "Playblast"), t(1, "\u{2713} Render")], false),
                g("Department: light", vec![t(5, "\u{2713} light (default)"), t(3, "light (slapcomp)"), t(4, "comp")], false),
                g("Version: v0003", vec![t(5, "v0004"), t(1, "\u{2713} v0003")], true),
            ]
        );
    }

    #[test]
    fn the_layer_menu_and_note_say_which_layer_plays() {
        // #58 as seen live: `default` not complete, best available plays
        // `chars`, and the clip now says two other layers are there.
        let takes = [
            take(Kind::Movie, "animation", None, "v0003"),
            take(Kind::Exr, "render", Some("chars"), "v0002"),
            take(Kind::Exr, "render", Some("env"), "v0002"),
            take(Kind::Exr, "render", Some("fx"), "v0002"),
        ];
        let best = Rule::best();
        assert_eq!(layer_note(&takes, 1, &best).as_deref(), Some("chars (+2)"));
        let (label, rows) = layer_submenu(&takes, 1, &best).unwrap();
        assert_eq!(label, "Layer: best available");
        let labels: Vec<&str> = rows.iter().map(|r| r.1.as_str()).collect();
        assert_eq!(labels, ["Best available", "\u{2713} chars", "env", "fx"]);
        let waiting = with_layer(&best, Some("default".into()));
        assert_eq!(layer_note(&takes, 1, &waiting).as_deref(), Some("chars (+2) · default not ready"));
        let (label, rows) = layer_submenu(&takes, 1, &waiting).unwrap();
        assert_eq!(label, "Layer: default  (not ready)");
        assert_eq!(rows.last().unwrap(), &(Some("default".to_string()), "default  (not ready)".to_string()));
        assert_eq!(layer_note(&takes, 0, &best), None, "a playblast movie has no layer");
        assert_eq!(layer_submenu(&takes[..1], 0, &best), None);
    }

    /// `department` `version` still rendering: of `layer`, or a playblast
    /// for None; frames 1001 to 1006, `there` of them on disk.
    fn coming(department: &str, layer: Option<&str>, version: &str, there: usize) -> Unfinished {
        let expected: Vec<i64> = (1001..=1006).collect();
        Unfinished {
            department: department.into(),
            layer: layer.unwrap_or_default().into(),
            version: version.into(),
            aov: th_pipe::discovery::Aov { path: "nowhere".into(), name: "beauty".into(), suffix: "exr".into() },
            there: expected[..there].to_vec(),
            expected,
            playblast: layer.is_none(),
        }
    }

    /// The Version rows with the shot's render on its way among them (#114).
    fn version_menu(
        takes: &[Take],
        shown: Option<usize>,
        coming: Option<&Unfinished>,
        playing: Option<usize>,
    ) -> Vec<(VersionPick, String)> {
        let rows = match shown {
            Some(shown) => submenus(takes, shown, last_of(takes)).swap_remove(2).rows,
            None => Vec::new(),
        };
        version_rows(takes, shown, rows, coming, playing)
    }

    #[test]
    fn the_version_menu_offers_the_render_on_its_way() {
        let mut takes = vec![
            take(Kind::Movie, "animation", None, "v0002"),
            take(Kind::Exr, "light", Some("default"), "v0001"),
            take(Kind::Exr, "light", Some("default"), "v0003"),
        ];
        let v4 = coming("light", Some("default"), "v0004", 3);
        let rule = rendering_rule(&v4).unwrap();
        assert_eq!(
            (rule.department.as_deref(), rule.kind, rule.layer.as_deref()),
            (Some("light"), Some(TakeKind::Render), Some("default"))
        );
        assert_eq!(rule.version, VersionRule::Pinned(Version::try_from("v0004".to_string()).unwrap()));
        let words = |rows: &[(VersionPick, String)]| rows.iter().map(|r| r.1.clone()).collect::<Vec<_>>();
        // Today's Version menu of v0003 lists only the finished versions.
        assert_eq!(words(&version_menu(&takes, Some(2), None, None)), ["\u{2713} v0003", "v0001"]);
        let rows = version_menu(&takes, Some(2), Some(&v4), None);
        assert_eq!(words(&rows), ["v0004 \u{b7} 3 of 6 frames", "\u{2713} v0003", "v0001"]);
        assert_eq!(rows[0].0, VersionPick::Rendering(rule.clone()));
        // Not on the playblast's menu, another stream.
        assert_eq!(words(&version_menu(&takes, Some(0), Some(&v4), None)), ["\u{2713} v0002"]);
        // A shot showing nothing yet is offered it alone.
        assert_eq!(words(&version_menu(&takes, None, Some(&v4), None)), ["v0004 \u{b7} 3 of 6 frames"]);
        // Picked, the clip plays its take: the row is that take's, ticked.
        takes.push(v4.take().unwrap());
        let rows = version_menu(&takes, Some(3), Some(&v4), Some(3));
        assert_eq!(words(&rows), ["\u{2713} v0004 \u{b7} 3 of 6 frames", "v0003", "v0001"]);
        assert_eq!(rows[0].0, VersionPick::Take(3));
        // Finished, its take is an ordinary one, and so is its row.
        takes.pop();
        takes.push(take(Kind::Exr, "light", Some("default"), "v0004"));
        assert_eq!(words(&version_menu(&takes, Some(3), Some(&v4), None)), ["\u{2713} v0004", "v0003", "v0001"]);
        // A playblast on its way: its frames play as a live take's, and
        // its menu is the department's playblasts.
        let mut takes = vec![take(Kind::Movie, "animation", None, "v0002")];
        let p3 = coming("animation", None, "v0003", 1);
        assert_eq!(words(&version_menu(&takes, Some(0), Some(&p3), None)), ["v0003 \u{b7} 1 frame, not finished", "\u{2713} v0002"]);
        takes.push(p3.take().unwrap());
        assert_eq!(takes[1].kind(), Kind::Live);
        let menu = submenus(&takes, 1, last_of(&takes));
        assert_eq!(menu[0].label, "Source: Playblast");
        let rows = version_rows(&takes, Some(1), menu[2].rows.clone(), Some(&p3), Some(1));
        assert_eq!(words(&rows), ["\u{2713} v0003 \u{b7} 1 frame, not finished", "v0002"]);
    }

    proptest! {
        /// Whatever the takes: the Version rows are the menu's own, in
        /// order, with the render on its way added once, in version order,
        /// exactly when it is of the stream shown (or nothing is) and no
        /// finished take is that version; a row added pins it.
        #[test]
        fn the_render_on_its_way_is_offered_once_where_it_belongs(
            takes in prop::collection::vec(arb_take(), 0..20),
            at in any::<prop::sample::Index>(),
            nothing in any::<bool>(),
            department in prop::sample::select(vec!["animation", "light", "comp"]),
            layer in prop::option::of(prop::sample::select(vec!["default", "slapcomp"])),
            version in prop::sample::select(vec!["v0001", "v0002", "v0003"]),
            there in 0usize..6,
        ) {
            let shown = (!takes.is_empty() && !nothing).then(|| at.index(takes.len()));
            let c = coming(department, layer, version, there);
            let base = version_menu(&takes, shown, None, None);
            let rows = version_menu(&takes, shown, Some(&c), None);
            let of_it = |t: &Take| t.department == department && t.layer() == layer
                && th_edit::takes::kind_of(t) == if layer.is_some() { TakeKind::Render } else { TakeKind::Playblast };
            let belongs = shown.is_none_or(|s| of_it(&takes[s]));
            let finished = takes.iter().any(|t| of_it(t) && t.version == version);
            let added: Vec<&(VersionPick, String)> = rows.iter().filter(|r| matches!(r.0, VersionPick::Rendering(_))).collect();
            prop_assert_eq!(added.len(), usize::from(belongs && !finished));
            let kept: Vec<&(VersionPick, String)> = rows.iter().filter(|r| matches!(r.0, VersionPick::Take(_))).collect();
            prop_assert_eq!(kept, base.iter().collect::<Vec<_>>());
            if let Some((VersionPick::Rendering(rule), label)) = added.first().copied() {
                prop_assert_eq!(label, &c.version_row().label());
                prop_assert_eq!(Some(rule.clone()), rendering_rule(&c));
                // Before the first older version listed (the menu lists
                // newest first).
                let key = th_pipe::naming::version_key(version);
                let at = rows.iter().position(|r| matches!(r.0, VersionPick::Rendering(_))).unwrap();
                let key_of = |r: &(VersionPick, String)| match &r.0 {
                    VersionPick::Take(t) => th_pipe::naming::version_key(&takes[*t].version),
                    VersionPick::Rendering(_) => key,
                };
                prop_assert!(rows[..at].iter().all(|r| key_of(r) >= key));
                prop_assert!(rows.get(at + 1).is_none_or(|r| key_of(r) < key));
            }
        }
    }

    fn arb_take() -> impl Strategy<Value = Take> {
        let kind = prop_oneof![Just(Kind::Movie), Just(Kind::Exr)];
        let department = prop::sample::select(vec!["animation", "light", "comp"]);
        let layer = prop::option::of(prop::sample::select(vec!["default", "slapcomp"]));
        let version = prop::sample::select(vec!["v0001", "v0002"]);
        (kind, department, layer, version).prop_map(|(k, d, l, v)| take(k, d, l, v))
    }

    fn marked(rows: &[(usize, String)]) -> Vec<usize> {
        rows.iter().filter(|(_, label)| unmarked(label).0).map(|&(t, _)| t).collect()
    }

    /// A row's words, as an oracle writes them: the plain label, with no
    /// mark of any kind in it.
    fn plain(take: &Take, streams_of_department: usize, column: usize) -> String {
        match column {
            0 => kind_word(take.kind()).to_owned(),
            1 => match take.layer() {
                Some(layer) if streams_of_department > 1 => format!("{} ({layer})", take.department),
                _ => take.department.clone(),
            },
            _ => take.version.clone(),
        }
    }

    proptest! {
        /// The mark is the tick before the label, as the menu bar ticks its
        /// current row, and nothing else: no row says "(shown)" any more,
        /// and a row without its tick is exactly the plain label of what it
        /// goes to, so a test or an agent reads a row by `unmarked`.
        #[test]
        fn the_shown_row_is_ticked_and_no_row_says_shown(takes in prop::collection::vec(arb_take(), 1..30), at in any::<prop::sample::Index>()) {
            let shown = at.index(takes.len());
            let menu = submenus(&takes, shown, last_of(&takes));
            for (column, submenu) in menu.iter().enumerate() {
                for (target, label) in &submenu.rows {
                    prop_assert!(!label.contains("(shown)") && !label.ends_with(' '), "{:?}", label);
                    let (ticked, words) = unmarked(label);
                    prop_assert_eq!(ticked, label.starts_with('\u{2713}'));
                    prop_assert!(!words.contains('\u{2713}'), "{:?} is ticked twice", label);
                    let same_department = takes.iter().filter(|t| t.kind() == takes[shown].kind() && t.department == takes[*target].department)
                        .map(Take::stream).collect::<std::collections::HashSet<_>>().len();
                    prop_assert_eq!(words, plain(&takes[*target], same_department, column));
                    let is_shown = match column {
                        0 => takes[*target].kind() == takes[shown].kind(),
                        1 => takes[*target].stream() == takes[shown].stream(),
                        _ => *target == shown,
                    };
                    prop_assert_eq!(ticked, is_shown, "{:?}", label);
                }
            }
            prop_assert_eq!(marked_row("light", true), "\u{2713} light");
            prop_assert_eq!(marked_row("light", false), "light");
            prop_assert_eq!(unmarked("light  (shown)"), (false, "light  (shown)"));
        }
    }

    proptest! {
        /// Source lists each kind the shot has once and goes to a take of
        /// it; Department lists every stream of the shown kind once and
        /// goes to its newest version; Version lists exactly the shown
        /// stream's takes, newest first. Each marks one row: the shown
        /// take's.
        #[test]
        fn each_submenu_lists_its_choices_once(takes in prop::collection::vec(arb_take(), 1..30), at in any::<prop::sample::Index>()) {
            let shown = at.index(takes.len());
            let menu = submenus(&takes, shown, last_of(&takes));
            prop_assert_eq!(menu.len(), 3);
            let groups: Vec<&Vec<(usize, String)>> = menu.iter().map(|s| &s.rows).collect();
            let targets = |rows: &Vec<(usize, String)>| rows.iter().map(|&(t, _)| t).collect::<Vec<_>>();

            let kinds: Vec<Kind> = targets(groups[0]).iter().map(|&t| takes[t].kind()).collect();
            let mut unique = kinds.clone();
            unique.dedup();
            prop_assert_eq!(unique.len(), kinds.len());
            prop_assert!(kinds.contains(&takes[shown].kind()));
            prop_assert_eq!(marked(groups[0]), vec![shown]);

            let streams: Vec<_> = targets(groups[1]).iter().map(|&t| takes[t].stream()).collect();
            let all: std::collections::HashSet<_> = takes.iter().filter(|t| t.kind() == takes[shown].kind()).map(Take::stream).collect();
            prop_assert_eq!(streams.len(), all.len());
            for &t in &targets(groups[1]) {
                prop_assert!(takes[t + 1..].iter().all(|o| o.stream() != takes[t].stream()), "the newest version");
            }
            let marked_department = marked(groups[1]);
            prop_assert_eq!(marked_department.len(), 1);
            prop_assert_eq!(takes[marked_department[0]].stream(), takes[shown].stream());

            let versions = targets(groups[2]);
            let expected: Vec<usize> = (0..takes.len()).rev().filter(|&t| takes[t].stream() == takes[shown].stream()).collect();
            prop_assert_eq!(versions, expected);
            prop_assert_eq!(marked(groups[2]), vec![shown]);
        }

        /// Only the Version submenu pins. A rule from a source or
        /// department row follows the newest version of that department,
        /// kind and layer; a Version row's rule pins exactly that take's
        /// version; no choice is Best available.
        #[test]
        fn only_a_version_row_pins(takes in prop::collection::vec(arb_take(), 1..30), at in any::<prop::sample::Index>()) {
            let shown = at.index(takes.len());
            let menu = submenus(&takes, shown, last_of(&takes));
            prop_assert_eq!(menu.iter().map(|s| s.pins).collect::<Vec<_>>(), vec![false, false, true]);
            for submenu in &menu {
                for &(t, _) in &submenu.rows {
                    let r = rule(Some(&takes[t]), submenu.pins);
                    prop_assert_eq!(r.department.as_deref(), Some(takes[t].department.as_str()));
                    prop_assert_eq!(r.kind, Some(th_edit::takes::kind_of(&takes[t])));
                    prop_assert_eq!(r.layer.as_deref(), takes[t].layer());
                    match submenu.pins {
                        true => prop_assert_eq!(r.version, VersionRule::Pinned(Version::try_from(takes[t].version.clone()).unwrap())),
                        false => prop_assert_eq!(r.version, VersionRule::Latest),
                    }
                }
            }
            prop_assert_eq!(rule(None, true), Rule::best());
        }

        /// The Layer submenu (#58): Best available first, then each layer
        /// of the shown kind (in the rule's department when it names one)
        /// once, the shown take's layer the one row marked shown, and a
        /// chosen layer no take fits listed as not ready, as its label
        /// says. A row sets only the rule's layer. The clip's note names
        /// the shown layer and counts the other rows of real layers.
        #[test]
        fn the_layer_submenu_lists_each_layer_once_and_sets_only_the_layer(
            takes in prop::collection::vec(arb_take(), 1..30),
            at in any::<prop::sample::Index>(),
            department in prop::option::of(prop::sample::select(vec!["animation", "light", "comp"])),
            layer in prop::option::of(prop::sample::select(vec!["default", "slapcomp", "chars"])),
            pinned in any::<bool>(),
        ) {
            let shown = at.index(takes.len());
            let department = department.filter(|d| *d == takes[shown].department);
            let version = if pinned { VersionRule::Pinned(Version::try_from("v0001".to_string()).unwrap()) } else { VersionRule::Latest };
            let rule = Rule { department: department.map(Into::into), kind: None, layer: layer.map(Into::into), version };
            let offered = layers(&takes, shown, &rule);
            let mut unique = offered.clone();
            unique.sort_unstable();
            unique.dedup();
            prop_assert_eq!(unique.len(), offered.len());
            for l in &offered {
                prop_assert!(takes.iter().any(|t| t.layer() == Some(l) && t.kind() == takes[shown].kind()
                    && rule.department.as_ref().is_none_or(|d| &t.department == d)));
            }
            let waiting = th_edit::takes::layer_falls_back(&takes, &rule);
            match layer_submenu(&takes, shown, &rule) {
                None => {
                    prop_assert!(offered.is_empty() && rule.layer.is_none());
                    prop_assert_eq!(layer_note(&takes, shown, &rule), None);
                }
                Some((label, rows)) => {
                    prop_assert_eq!(&rows[0], &(None, "Best available".to_string()));
                    let real: Vec<&str> = rows[1..].iter().filter(|r| !r.1.ends_with(NOT_READY)).map(|r| r.0.as_deref().unwrap()).collect();
                    prop_assert_eq!(&real, &offered);
                    let marked: Vec<&str> = rows.iter().filter(|r| unmarked(&r.1).0).map(|r| r.0.as_deref().unwrap()).collect();
                    for (layer, label) in &rows[1..] {
                        let words = unmarked(label).1;
                        prop_assert_eq!(words.strip_suffix(NOT_READY).unwrap_or(words), layer.as_deref().unwrap(), "{:?}", label);
                    }
                    prop_assert_eq!(marked, takes[shown].layer().filter(|l| offered.contains(l)).into_iter().collect::<Vec<_>>());
                    let not_ready: Vec<&str> = rows.iter().filter(|r| r.1.ends_with(NOT_READY)).map(|r| r.0.as_deref().unwrap()).collect();
                    let chosen_missing = rule.layer.as_deref().filter(|c| !offered.contains(c));
                    prop_assert_eq!(not_ready, chosen_missing.into_iter().collect::<Vec<_>>());
                    match rule.layer.as_deref() {
                        None => prop_assert_eq!(label, "Layer: best available"),
                        Some(c) => prop_assert_eq!(label, format!("Layer: {c}{}", if waiting { NOT_READY } else { "" })),
                    }
                    for (row, _) in rows {
                        let set = with_layer(&rule, row.clone());
                        prop_assert_eq!(&set.layer, &row);
                        prop_assert_eq!(Rule { layer: rule.layer.clone(), ..set }, rule.clone());
                    }
                }
            }
            if let Some(shown_layer) = takes[shown].layer() {
                let others = offered.iter().filter(|l| **l != shown_layer).count();
                let mut expected = if others == 0 { shown_layer.to_string() } else { format!("{shown_layer} (+{others})") };
                if waiting {
                    expected = format!("{expected} · {} not ready", rule.layer.as_deref().unwrap());
                }
                prop_assert_eq!(layer_note(&takes, shown, &rule), Some(expected));
            } else {
                prop_assert_eq!(layer_note(&takes, shown, &rule), None);
            }
        }

        /// A take key goes where the menu would (#47): a version step to
        /// the next newer or older take of the shown stream, pinned; a
        /// department step to the neighbouring Department row's take; a
        /// source step to the neighbouring Source row's take, neither
        /// pinned. Stepping back undoes a step; nothing past either end.
        #[test]
        fn a_take_key_steps_to_the_menus_neighbour(
            takes in prop::collection::vec(arb_take(), 1..30),
            at in any::<prop::sample::Index>(),
            axis in prop_oneof![Just(TakeAxis::Version), Just(TakeAxis::Department), Just(TakeAxis::Source)],
            delta in prop_oneof![Just(-1i8), Just(1i8)],
        ) {
            let shown = at.index(takes.len());
            let menu = submenus(&takes, shown, last_of(&takes));
            // The menu's rows in step order: versions oldest first, the
            // rest as listed.
            let (rows, pins): (Vec<usize>, bool) = match axis {
                TakeAxis::Version => (menu[2].rows.iter().rev().map(|&(t, _)| t).collect(), true),
                TakeAxis::Department => (menu[1].rows.iter().map(|&(t, _)| t).collect(), false),
                TakeAxis::Source => (menu[0].rows.iter().map(|&(t, _)| t).collect(), false),
            };
            let same_row = |t: usize| match axis {
                TakeAxis::Version => t == shown,
                TakeAxis::Department => takes[t].stream() == takes[shown].stream(),
                TakeAxis::Source => takes[t].kind() == takes[shown].kind(),
            };
            let i = rows.iter().position(|&t| same_row(t)).expect("the shown row");
            let expected = i.checked_add_signed(isize::from(delta)).and_then(|j| rows.get(j).copied());
            let got = step(&takes, shown, axis, delta, last_of(&takes));
            prop_assert_eq!(got, expected.map(|t| (t, pins)));
            if axis == TakeAxis::Version
                && let Some((to, _)) = got
            {
                prop_assert_eq!(step(&takes, to, axis, -delta, last_of(&takes)), Some((shown, true)));
            }
        }
    }
}
