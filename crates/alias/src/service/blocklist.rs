//! The operator's list of refused senders, reloaded from its file.

use std::{collections::HashSet, path::PathBuf, sync::RwLock, time::SystemTime};

use crate::address::{normalize, split};

use super::{BlockState, Blocklist};

impl Blocklist {
    pub fn new(path: Option<PathBuf>) -> Self {
        let list = Self {
            path,
            state: RwLock::new((BlockState::default(), None)),
        };
        list.reload_if_changed();
        list
    }

    pub fn parse(text: &str) -> usize {
        Self::parse_state(text).len()
    }

    fn parse_state(text: &str) -> Vec<String> {
        text.lines()
            .map(|line| {
                line.split('#')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase()
            })
            .filter(|line| !line.is_empty())
            .collect()
    }

    pub(super) fn build(text: &str) -> BlockState {
        let mut state = BlockState::default();
        for entry in Self::parse_state(text) {
            if let Some(suffix) = entry.strip_prefix("*.") {
                state.suffixes.push(suffix.to_owned());
            } else if let Some(domain) = entry.strip_prefix('@') {
                state.domains.insert(domain.to_owned());
            } else if entry.contains('@') {
                state.addresses.insert(entry);
            } else {
                state.domains.insert(entry);
            }
        }
        state
    }

    /// Loads the file again when its modification time changed. Called at start and by a timer.
    pub fn reload_if_changed(&self) {
        let Some(path) = &self.path else { return };
        let modified = std::fs::metadata(path)
            .and_then(|meta| meta.modified())
            .ok();
        {
            let current = self.state.read().unwrap_or_else(|e| e.into_inner());
            if current.1 == modified && modified.is_some() {
                return;
            }
        }
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let state = Self::build(&text);
                let entries = state.addresses.len() + state.domains.len() + state.suffixes.len();
                *self.state.write().unwrap_or_else(|e| e.into_inner()) = (state, modified);
                tracing::info!(entries, "the sender block list was loaded");
            }
            Err(error) => {
                tracing::warn!(%error, "the sender block list cannot be read, keeping the old one");
            }
        }
    }

    pub fn is_blocked(&self, sender: &str) -> bool {
        let sender = normalize(sender);
        let state = self.state.read().unwrap_or_else(|e| e.into_inner());
        let domain = sender
            .rsplit_once('@')
            .map_or(sender.as_str(), |(_, domain)| domain);
        state.0.addresses.contains(&sender)
            || state.0.domains.contains(domain)
            || state.0.suffixes.iter().any(|suffix| {
                domain == suffix
                    || domain
                        .strip_suffix(suffix.as_str())
                        .is_some_and(|front| front.ends_with('.'))
            })
    }
}
