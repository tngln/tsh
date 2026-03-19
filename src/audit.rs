use serde::{Deserialize, Serialize};
use std::{
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntry {
    pub ts: String,
    pub event: String,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub exit_code: Option<i32>,
    pub duration_ms: Option<u128>,
    pub program: Option<String>,
    pub status: Option<String>,
    pub run_id: Option<String>,
}

#[derive(Debug)]
pub struct AuditLogger {
    path: PathBuf,
    entries: Vec<AuditEntry>,
    next_run_id: u64,
}

impl AuditLogger {
    pub fn new(workspace_root: &Path) -> Self {
        let path = std::env::var_os("TSH_AUDIT_LOG")
            .map(PathBuf::from)
            .unwrap_or_else(|| workspace_root.join(".tsh-audit.jsonl"));
        Self {
            path,
            entries: Vec::new(),
            next_run_id: 1,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn entries(&self) -> &[AuditEntry] {
        &self.entries
    }

    pub fn next_run_id(&mut self) -> String {
        let id = format!("run-{:06}", self.next_run_id);
        self.next_run_id += 1;
        id
    }

    pub fn log_command(
        &mut self,
        command: String,
        started_at: SystemTime,
        duration: Duration,
        exit_code: i32,
    ) -> Result<(), String> {
        self.log(AuditEntry {
            ts: format_timestamp(started_at)?,
            event: "command".to_string(),
            command: Some(command),
            args: Vec::new(),
            exit_code: Some(exit_code),
            duration_ms: Some(duration.as_millis()),
            program: None,
            status: None,
            run_id: None,
        })
    }

    pub fn log_process(&mut self, entry: AuditEntry) -> Result<(), String> {
        self.log(entry)
    }

    fn log(&mut self, entry: AuditEntry) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                format!(
                    "failed to create audit log directory '{}': {error}",
                    parent.display()
                )
            })?;
        }
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|error| {
                format!(
                    "failed to open audit log '{}': {error}",
                    self.path.display()
                )
            })?;
        let line = serde_json::to_string(&entry)
            .map_err(|error| format!("failed to serialize audit entry: {error}"))?;
        writeln!(file, "{line}").map_err(|error| {
            format!(
                "failed to write audit log '{}': {error}",
                self.path.display()
            )
        })?;
        self.entries.push(entry);
        Ok(())
    }
}

pub fn format_timestamp(ts: SystemTime) -> Result<String, String> {
    OffsetDateTime::from(ts)
        .format(&Rfc3339)
        .map_err(|error| format!("failed to format timestamp: {error}"))
}

#[cfg(test)]
mod tests {
    use super::{AuditLogger, format_timestamp};
    use std::{
        fs,
        time::{Duration, SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn writes_audit_entries_to_disk() {
        let root = std::env::temp_dir().join("tsh-audit-test");
        fs::create_dir_all(&root).expect("root should exist");
        let path = root.join(".tsh-audit.jsonl");
        let _ = fs::remove_file(&path);

        let mut logger = AuditLogger::new(&root);
        logger
            .log_command(
                "echo hi".to_string(),
                SystemTime::now(),
                Duration::from_millis(5),
                0,
            )
            .expect("audit log should succeed");

        let content = fs::read_to_string(&path).expect("audit file should exist");
        assert!(content.contains("\"event\":\"command\""));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn formats_rfc3339_timestamps() {
        let timestamp = format_timestamp(UNIX_EPOCH).expect("timestamp should format");
        assert!(timestamp.starts_with("1970-01-01T00:00:00"));
    }
}
