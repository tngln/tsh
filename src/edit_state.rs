use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoEntry {
    Missing,
    Text(String),
}

#[derive(Debug, Default)]
pub struct EditState {
    undo: HashMap<PathBuf, UndoEntry>,
}

impl EditState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_snapshot(&mut self, path: PathBuf, snapshot: UndoEntry) {
        self.undo.insert(path, snapshot);
    }

    pub fn take_snapshot(&mut self, path: &Path) -> Option<UndoEntry> {
        self.undo.remove(path)
    }
}
