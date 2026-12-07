//! The row of buttons that ends every dialog (the convention's button
//! row, primer's `button_row`): extras far left, then the Cancel role
//! (Cancel, or Close where there is nothing to cancel), then the primary,
//! which ends the row. One order in every dialog: `[extras] … [Close]
//! [Primary]`.

use primer::prelude::*;

use crate::look;

/// What a button is for in its dialog's footer, in the order they are
/// drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Role {
    /// Something else the dialog does (Show in Folder, Placeholder,
    /// Discard): far left.
    Extra,
    /// Leaves the dialog and changes nothing (Cancel, Close).
    Cancel,
    /// What the dialog is for: the one filled button, at the far right.
    Primary,
}

/// A dialog's buttons, given in any order, drawn in the convention's.
pub(crate) struct Footer<M> {
    buttons: Vec<(Role, &'static str, String, M)>,
}

impl<M: Clone + 'static> Footer<M> {
    pub(crate) fn new() -> Self {
        Self { buttons: Vec::new() }
    }

    fn with(mut self, role: Role, id: &'static str, words: impl Into<String>, message: M) -> Self {
        debug_assert!(role == Role::Extra || self.buttons.iter().all(|b| b.0 != role), "one {role:?} per dialog");
        self.buttons.push((role, id, words.into(), message));
        self
    }

    /// An extra button, at the far left.
    pub(crate) fn extra(self, id: &'static str, words: impl Into<String>, message: M) -> Self {
        self.with(Role::Extra, id, words, message)
    }

    /// The button that leaves the dialog: Cancel, or Close.
    pub(crate) fn cancel(self, id: &'static str, words: impl Into<String>, message: M) -> Self {
        self.with(Role::Cancel, id, words, message)
    }

    /// The dialog's primary button, which ends the row.
    pub(crate) fn primary(self, id: &'static str, words: impl Into<String>, message: M) -> Self {
        self.with(Role::Primary, id, words, message)
    }

    /// The buttons as drawn, left to right: extras in the order given,
    /// then the Cancel role, then the primary.
    #[cfg(test)]
    pub(crate) fn order(&self) -> Vec<(Role, &str)> {
        let mut order: Vec<(Role, &str)> = self.buttons.iter().map(|(role, _, words, _)| (*role, words.as_str())).collect();
        order.sort_by_key(|(role, _)| *role);
        order
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.buttons.is_empty()
    }

    /// The row, as primer's button row lays it out.
    pub(crate) fn element(mut self) -> Element<M> {
        self.buttons.sort_by_key(|(role, ..)| *role);
        let mut row = button_row();
        for (role, id, words, message) in self.buttons {
            let label = text(words).font_size(look::BODY);
            let button = match role {
                // The convention's jade (accent_deep, on_accent words): a
                // dialog is not the picture, so D1 lets it be. A primer
                // button is Secondary until it is told otherwise.
                Role::Primary => button(Id::new(id), label).intent(Intent::Primary),
                Role::Extra | Role::Cancel => look::button(Id::new(id), label),
            };
            let button = button.padding(Padding::from([5.0, 14.0])).on_press(move || message.clone());
            row = if role == Role::Extra { row.start(button) } else { row.push(button) };
        }
        row.into()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use proptest::prelude::*;

    /// The rule, for a footer's buttons as drawn: extras first, at most
    /// one Cancel and one primary, Cancel right before the primary, and
    /// the primary last.
    pub(crate) fn follows_the_rule(order: &[(Role, &str)]) -> Result<(), String> {
        let roles: Vec<Role> = order.iter().map(|(role, _)| *role).collect();
        if !roles.is_sorted() {
            return Err(format!("not extras, Cancel, primary: {order:?}"));
        }
        for role in [Role::Cancel, Role::Primary] {
            if roles.iter().filter(|r| **r == role).count() > 1 {
                return Err(format!("two of {role:?}: {order:?}"));
            }
        }
        if roles.contains(&Role::Primary) && roles.last() != Some(&Role::Primary) {
            return Err(format!("the primary does not end the row: {order:?}"));
        }
        Ok(())
    }

    proptest! {
        /// Whatever order a dialog gives its buttons in, they are drawn
        /// extras, Cancel, primary, extras keeping their own order.
        #[test]
        fn buttons_are_drawn_extras_cancel_primary(
            extras in 0usize..3, cancel in any::<bool>(), primary in any::<bool>(), at in 0usize..6,
        ) {
            let mut given: Vec<Role> = std::iter::repeat_n(Role::Extra, extras).collect();
            if cancel {
                given.insert(at.min(given.len()), Role::Cancel);
            }
            if primary {
                given.insert((at / 2).min(given.len()), Role::Primary);
            }
            let mut footer = Footer::<u8>::new();
            for (i, role) in given.iter().enumerate() {
                let words = format!("{role:?} {i}");
                footer = match role {
                    Role::Extra => footer.extra("e", words, 0),
                    Role::Cancel => footer.cancel("c", words, 1),
                    Role::Primary => footer.primary("p", words, 2),
                };
            }
            let order = footer.order();
            prop_assert_eq!(order.len(), given.len());
            prop_assert!(follows_the_rule(&order).is_ok(), "{:?}", order);
            let extras_drawn: Vec<&str> = order.iter().filter(|(r, _)| *r == Role::Extra).map(|(_, w)| *w).collect();
            let mut extras_given: Vec<String> = Vec::new();
            for (i, role) in given.iter().enumerate() {
                if *role == Role::Extra {
                    extras_given.push(format!("{role:?} {i}"));
                }
            }
            prop_assert_eq!(extras_drawn, extras_given.iter().map(String::as_str).collect::<Vec<_>>());
        }
    }
}
