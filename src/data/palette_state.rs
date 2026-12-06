use serde::{Deserialize, Serialize};

use super::{JsonStore, StoreLocation};

/// Persisted palette history: past queries and recently run command tokens,
/// both newest first.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PaletteState {
    queries: Vec<String>,
    commands: Vec<String>,
}

impl JsonStore for PaletteState {
    const FILE: &'static str = "palette.json";
    const LOCATION: StoreLocation = StoreLocation::Data;
}

impl PaletteState {
    pub const MAX_COMMANDS: usize = 12;

    pub fn push_query(&mut self, query: String, max: usize) {
        if super::push_recent(&mut self.queries, query, max) {
            self.save();
        }
    }

    pub fn push_command(&mut self, token: String, max: usize) {
        if super::push_recent(&mut self.commands, token, max) {
            self.save();
        }
    }

    pub fn queries(&self) -> &[String] {
        &self.queries
    }

    pub fn commands(&self) -> &[String] {
        &self.commands
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_is_first_and_duplicates_move_up() {
        let mut store = PaletteState::default();
        store.push_query("a".into(), 30);
        store.push_query("b".into(), 30);
        store.push_query("a".into(), 30);
        store.push_command("PlayPause".into(), 12);
        store.push_command("NextTrack".into(), 12);
        store.push_command("PlayPause".into(), 12);
        assert_eq!(store.queries(), &["a", "b"]);
        assert_eq!(store.commands(), &["PlayPause", "NextTrack"]);
    }

    #[test]
    fn caps_both_lists() {
        let mut store = PaletteState::default();
        for i in 0..40 {
            store.push_query(i.to_string(), 30);
        }
        for i in 0..20 {
            store.push_command(i.to_string(), 12);
        }
        assert_eq!(store.queries().len(), 30);
        assert_eq!(store.commands().len(), PaletteState::MAX_COMMANDS);
        assert_eq!(store.commands()[0], "19");
    }

    #[test]
    fn a_duplicate_at_the_front_does_not_change_the_list() {
        let mut store = PaletteState::default();
        store.push_query("a".into(), 30);
        store.push_query("a".into(), 30);
        assert_eq!(store.queries(), &["a"]);
    }
}
