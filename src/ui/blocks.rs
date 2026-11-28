//! What a collapsible block is — one mechanism, two screens (saved-screens
//! S4): the radio (`radio.rs`) folds its blocks through its own
//! `RowKind::Block` row and the favourites screen (`mod.rs`) through its
//! own typed rows, but the fold memory, the `▾`/`▸` label and the
//! count-as-fact read from here, so the two screens fold alike, talk alike
//! and stay alike. Session-only throughout: a fold is never written to
//! disk (radio-folds S2).

use std::collections::HashMap;

/// The session's fold memory (radio-folds S2): the fold of every block seen
/// this session, keyed per block — and per place where a place owns the
/// block (`top|favourites`, `favourites|library`) — never written to disk.
/// A key the memory does not hold answers the block's own default, given to
/// [`Self::folded`] on every read, so a screen that never folded still
/// opens on its blocks' defaults.
#[derive(Debug, Default)]
pub(crate) struct Folds {
    /// The fold each touched block sits under: `true` folded, `false`
    /// expanded. Absent means the block's own default answered.
    states: HashMap<String, bool>,
}

impl Folds {
    /// Whether the block `key` names sits folded, answering the block's
    /// own default when this session never touched it (radio-folds S2).
    #[must_use]
    pub(crate) fn folded(&self, key: &str, folded_by_default: bool) -> bool {
        self.states.get(key).copied().unwrap_or(folded_by_default)
    }

    /// Flips the fold of the block `key` names opposite its current state.
    /// The fold is the session's only: it lands in the memory, never in a
    /// store or on disk.
    pub(crate) fn toggle(&mut self, key: String, folded: bool) {
        self.states.insert(key, !folded);
    }
}

/// The block's label (radio-folds S1): the state icon first — `▸` folded,
/// `▾` expanded — one space, then the title.
#[must_use]
pub(crate) fn label(folded: bool, title: &str) -> String {
    format!("{} {title}", if folded { "▸" } else { "▾" })
}

/// The block's count as its fact (radio-folds S1), in the place's own
/// wording through the same [`super::plural`] the screens' headers use: a
/// folded block must say what it hides (`220 regions`, `3 favourites`,
/// `2 tracks`).
#[must_use]
pub(crate) fn fact(count: usize, one: &str, many: &str) -> String {
    super::plural(count, one, many)
}
