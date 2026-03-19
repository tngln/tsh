use crate::{
    audit::AuditLogger,
    builtins::{BuiltinOutcome, execute, execute_with_stdin},
    diagnostics::DiagnosticsStore,
    edit_state::EditState,
    history::HistoryStore,
    job_manager::JobManager,
    output::OutputMode,
    parser::ParsedCommand,
};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static TEST_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(crate) struct TestDirs {
    base: PathBuf,
    pub(crate) root: PathBuf,
}

impl TestDirs {
    pub(crate) fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time should be after epoch")
            .as_nanos();
        let counter = TEST_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);

        let base = std::env::temp_dir().join(format!("tsh-builtins-{nonce}-{counter}"));
        let root = base.join("root");
        fs::create_dir_all(&root).expect("root directory should be created");

        Self { base, root }
    }
}

impl Drop for TestDirs {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

pub(crate) fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().expect("path should canonicalize")
}

pub(crate) fn execute_once(
    command: &ParsedCommand,
    cwd: &mut PathBuf,
    policy: &crate::capability::CapabilityPolicy,
    output_mode: OutputMode,
) -> Result<BuiltinOutcome, String> {
    execute(
        command,
        cwd,
        policy,
        output_mode,
        &mut EditState::new(),
        &mut HashMap::new(),
        &mut HistoryStore::new(),
        &mut JobManager::new(),
        &mut AuditLogger::new(policy.workspace_root()),
        &mut DiagnosticsStore::new(),
    )
}

pub(crate) fn execute_with_input(
    command: &ParsedCommand,
    cwd: &mut PathBuf,
    policy: &crate::capability::CapabilityPolicy,
    output_mode: OutputMode,
    edit_state: &mut EditState,
    stdin: Option<&str>,
) -> Result<BuiltinOutcome, String> {
    execute_with_stdin(
        command,
        cwd,
        policy,
        output_mode,
        edit_state,
        &mut HashMap::new(),
        &mut HistoryStore::new(),
        &mut JobManager::new(),
        &mut AuditLogger::new(policy.workspace_root()),
        &mut DiagnosticsStore::new(),
        stdin,
    )
}
