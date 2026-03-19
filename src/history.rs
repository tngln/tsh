use std::time::{Duration, SystemTime};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub id: u64,
    pub command: String,
    pub timestamp: String,
    pub exit_code: i32,
    pub duration_ms: u128,
}

#[derive(Debug, Default)]
pub struct HistoryStore {
    next_id: u64,
    entries: Vec<HistoryEntry>,
}

impl HistoryStore {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            entries: Vec::new(),
        }
    }

    pub fn record(
        &mut self,
        command: String,
        started_at: SystemTime,
        duration: Duration,
        exit_code: i32,
    ) -> Result<(), String> {
        let timestamp = OffsetDateTime::from(started_at)
            .format(&Rfc3339)
            .map_err(|error| format!("failed to format history timestamp: {error}"))?;
        self.entries.push(HistoryEntry {
            id: self.next_id,
            command,
            timestamp,
            exit_code,
            duration_ms: duration.as_millis(),
        });
        self.next_id += 1;
        Ok(())
    }

    pub fn entries(&self) -> &[HistoryEntry] {
        &self.entries
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}
