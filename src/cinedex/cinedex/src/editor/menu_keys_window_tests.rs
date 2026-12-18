//! The menus' access keys as the window has them: the editor's whole view
//! laid out at a window's size and sent the keys a person presses, Alt and
//! a menu's underlined letter, then the underlined letter of a row in the
//! menu it opened (Remy, 2026-12-01: the letters were underlined and
//! Alt+F did nothing).

use primer::keyboard::Key;
use primer::widget::custom::{Ctx, Cursor, Event, Layout as Placed, LayoutCtx, Limits, Shell, StateStore, Status, Widget, keyboard};
use proptest::prelude::*;

use super::menu_bar::{Entry, State, headings};
use super::timeline_window_tests::{FixedText, Kept};
use super::*;

const WINDOW: Size = Size { width: 1600.0, height: 1000.0 };
const ALT: Modifiers = Modifiers { alt: true, ..Modifiers::NONE };

struct Window {
    editor: Editor,
    store: StateStore,
    clipboard: Kept,
    _prefs: tempfile::TempDir,
}

impl Window {
    fn new(origin: Origin) -> Self {
        let prefs = tempfile::tempdir().expect("a folder for the prefs");
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts/project_template");
        let paths = ProjectPaths { root: root.clone(), pipeline: root.clone(), config: root.join("_config") };
        let ocio = root.join("_config/ocio/tumblehead.ocio").to_string_lossy().replace('\\', "/");
        let colour = Colour::open(&ocio).expect("the template's OCIO config");
        let layout = prefs.path().join("layout.json");
        let edit = WorkingEdit::new(24, [1920, 1080], "00:00:00:00");
        let editor = Editor::with(paths, ocio, Document::new(edit, origin), colour, None, None, Some(layout));
        let mut window = Window { editor, store: StateStore::new(), clipboard: Kept::default(), _prefs: prefs };
        window.draw();
        window
    }

    /// One frame drawn and the store pruned, as after every message;
    /// whether a menu (or any overlay) is open over the page.
    fn draw(&mut self) -> bool {
        let theme = Theme::dark();
        let view = self.editor.view(window::Id::MAIN);
        let node = view.layout(&Limits::new(Size::ZERO, WINDOW), LayoutCtx { measurer: &FixedText, store: &self.store, theme: &theme });
        self.store.begin_draw();
        let ctx = Ctx {
            cursor: Cursor::Unavailable,
            theme: &theme,
            store: &self.store,
            measurer: &FixedText,
            visible: Rectangle::new(Point::new(0.0, 0.0), WINDOW),
        };
        drop(view.draw(Placed::new(&node), ctx));
        let open = view.overlay(Placed::new(&node), ctx).is_some();
        self.store.prune();
        open
    }

    /// A key pressed: the open menu takes it first, as the runtime routes
    /// it, then the page, then (when nothing took it) the editor's
    /// `on_key`. What was sent goes to the editor; the window draws.
    fn key(&mut self, key: Key, modifiers: Modifiers) -> Vec<String> {
        self.send(Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers }), modifiers)
    }

    /// Alt and `letter` as a person types them: Alt goes down, the letter
    /// is pressed and let go, then Alt is let go.
    fn alt_letter(&mut self, letter: char) -> Vec<String> {
        self.send(Event::Keyboard(keyboard::Event::ModifiersChanged(ALT)), ALT);
        let said = self.key(Key::Character(letter), ALT);
        self.send(Event::Keyboard(keyboard::Event::KeyReleased { key: Key::Character(letter), modifiers: ALT }), ALT);
        self.send(Event::Keyboard(keyboard::Event::ModifiersChanged(Modifiers::NONE)), Modifiers::NONE);
        said
    }

    /// `event` routed as the runtime routes it.
    fn send(&mut self, event: Event, modifiers: Modifiers) -> Vec<String> {
        let theme = Theme::dark();
        let mut messages = Vec::new();
        {
            let mut view = self.editor.view(window::Id::MAIN);
            let node = view.layout(&Limits::new(Size::ZERO, WINDOW), LayoutCtx { measurer: &FixedText, store: &self.store, theme: &theme });
            let ctx = Ctx {
                cursor: Cursor::Unavailable,
                theme: &theme,
                store: &self.store,
                measurer: &FixedText,
                visible: Rectangle::new(Point::new(0.0, 0.0), WINDOW),
            };
            let mut captured = false;
            if let Some(mut overlay) = view.overlay(Placed::new(&node), ctx).filter(|o| o.interactive) {
                let placed = overlay
                    .content
                    .layout(&Limits::new(Size::ZERO, WINDOW), LayoutCtx { measurer: &FixedText, store: &self.store, theme: &theme });
                let mut shell =
                    Shell::new(&mut messages, &mut self.store, &FixedText, &mut self.clipboard, &theme, Cursor::Unavailable, modifiers);
                // Keys need no placement: the menu reads none for them.
                captured =
                    overlay.content.on_event(&event, Placed::new(&placed), &mut shell) == Status::Captured || overlay.modal.is_some();
            }
            if !captured {
                let mut shell =
                    Shell::new(&mut messages, &mut self.store, &FixedText, &mut self.clipboard, &theme, Cursor::Unavailable, modifiers);
                captured = view.on_event(&event, Placed::new(&node), &mut shell) == Status::Captured;
            }
            if !captured
                && let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers }) = &event
                && let Some(message) = self.editor.on_key(window::Id::MAIN, key.clone(), *modifiers)
            {
                messages.push(message);
            }
        }
        let said = messages.iter().map(|m| format!("{m:?}")).collect();
        for message in messages {
            drop(self.editor.update(message));
        }
        self.draw();
        said
    }
}

/// The letter `label`'s `&` marks, lower-cased.
fn access(label: &str) -> Option<char> {
    let at = label.find('&')?;
    label[at + 1..].chars().next().map(|c| c.to_ascii_lowercase())
}

/// Alt tapped alone: pressed, let go, nothing between.
fn tap_alt(window: &mut Window) {
    window.send(Event::Keyboard(keyboard::Event::ModifiersChanged(ALT)), ALT);
    window.send(Event::Keyboard(keyboard::Event::KeyPressed { key: Key::Unidentified, modifiers: ALT }), ALT);
    window.send(Event::Keyboard(keyboard::Event::ModifiersChanged(Modifiers::NONE)), Modifiers::NONE);
}

/// Of the menu at `index` of the bar `state` makes: its title's letter,
/// and the letter, message and words of a row of it that can be chosen
/// (not Exit, which would close the window).
fn menu_and_row(state: &State, index: usize, pick: usize) -> (char, Option<(char, String, &'static str)>) {
    let heading = headings(state).into_iter().nth(index).expect("a menu");
    let title = access(heading.label).expect("every title has a letter");
    let rows: Vec<(char, String, &'static str)> = heading
        .entries
        .into_iter()
        .filter_map(|entry| match entry {
            Entry::Item { label, message, enabled: true, .. } if !matches!(message, Message::CloseRequested) => {
                access(label).map(|c| (c, format!("{message:?}"), label))
            }
            _ => None,
        })
        .collect();
    let row = (!rows.is_empty()).then(|| rows[pick % rows.len()].clone());
    (title, row)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 12, ..ProptestConfig::default() })]

    /// Alt held with a menu's underlined letter opens it, and so does Alt
    /// tapped then the letter (the Windows habit Remy has, 2026-12-01);
    /// then a row's underlined letter, alone, chooses that row.
    #[test]
    #[cfg_attr(target_os = "macos", ignore = "the menus are the native bar there, not in the window")]
    fn a_menus_letter_opens_it_and_a_rows_letter_chooses_it(index in 0usize..4, pick in 0usize..20, tapped in any::<bool>()) {
        let mut window = Window::new(Origin::Working { name: "Cut".into(), version: Some("v0001".into()) });
        let (title, row) = menu_and_row(&window.editor.menu_state(), index, pick);
        prop_assert!(!window.draw(), "nothing open at first");
        let said = if tapped {
            tap_alt(&mut window);
            window.key(Key::Character(title), Modifiers::NONE)
        } else {
            window.alt_letter(title)
        };
        prop_assert!(said.is_empty(), "opening the menu sent {:?}", said);
        prop_assert!(window.draw(), "{} {} opened no menu", if tapped { "Alt, then" } else { "Alt+" }, title);
        if let Some((letter, message, label)) = row {
            let said = window.key(Key::Character(letter), Modifiers::NONE);
            prop_assert_eq!(said, vec![message], "{}", label);
        }
    }

    /// A letter with no tap before it is the window's key, as ever: F
    /// fits the timeline and opens no menu.
    #[test]
    fn a_letter_without_alt_is_the_windows(_any in 0u8..1) {
        let mut window = Window::new(Origin::Untitled);
        let said = window.key(Key::Character('f'), Modifiers::NONE);
        prop_assert_eq!(said, vec!["FitTimeline".to_owned()]);
        prop_assert!(!window.draw());
    }
}
