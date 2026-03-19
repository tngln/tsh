use crate::{
    audit::AuditLogger,
    builtins::{self, BuiltinOutcome},
    capability::{CapabilityPolicy, display_path},
    command::CommandOutcome,
    diagnostics::DiagnosticsStore,
    edit_state::EditState,
    glob::expand_command_globs,
    history::HistoryStore,
    job_manager::JobManager,
    output::OutputMode,
    parser::{
        self, ControlOperator, ParsedCommand, ParsedLine, ParsedPipeline, ParsedRedirect,
        RedirectMode,
    },
};
use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::SystemTime,
};

pub struct Shell {
    cwd: PathBuf,
    policy: CapabilityPolicy,
    default_output_mode: OutputMode,
    edit_state: EditState,
    env_vars: HashMap<String, String>,
    history: HistoryStore,
    jobs: JobManager,
    audit: AuditLogger,
    diagnostics: DiagnosticsStore,
    last_exit_status: i32,
}

#[derive(Debug)]
struct CommandExecution {
    rendered_output: Option<String>,
    continue_shell: bool,
    status: i32,
}

#[derive(Debug)]
struct PipelineExecution {
    rendered_output: Option<String>,
    continue_shell: bool,
    status: i32,
}

#[derive(Debug)]
struct LineExecution {
    outputs: Vec<String>,
    continue_shell: bool,
    status: i32,
}

impl Shell {
    pub fn new(_workspace_root: PathBuf, policy: CapabilityPolicy) -> Result<Self, String> {
        let audit = AuditLogger::new(policy.workspace_root());
        Ok(Self {
            cwd: policy.workspace_root().to_path_buf(),
            policy,
            default_output_mode: OutputMode::from_env()?,
            edit_state: EditState::new(),
            env_vars: std::env::vars().collect(),
            history: HistoryStore::new(),
            jobs: JobManager::new(),
            audit,
            diagnostics: DiagnosticsStore::new(),
            last_exit_status: 0,
        })
    }

    pub fn run(&mut self) -> Result<(), String> {
        println!(
            "tsh: restricted shell rooted at {}",
            display_path(self.policy.workspace_root())
        );
        println!("tsh: use 'help' to list builtins and policy controls");

        let stdin = io::stdin();

        loop {
            print!("tsh:{}> ", self.display_path(&self.cwd));
            io::stdout()
                .flush()
                .map_err(|error| format!("failed to flush stdout: {error}"))?;

            let mut line = String::new();
            let bytes_read = stdin
                .read_line(&mut line)
                .map_err(|error| format!("failed to read line: {error}"))?;

            if bytes_read == 0 {
                println!();
                break;
            }

            let line = line.trim();
            if line.is_empty() {
                continue;
            }

            match self.execute_top_level_line(line, true) {
                Ok(result) => {
                    for output in result.outputs {
                        print!("{output}");
                    }
                    if !result.continue_shell {
                        break;
                    }
                }
                Err(error) => eprintln!("error: {error}"),
            }
        }

        Ok(())
    }

    pub fn run_command(&mut self, line: &str) -> Result<i32, String> {
        let result = self.execute_top_level_line(line.trim(), true)?;
        for output in result.outputs {
            print!("{output}");
        }
        Ok(result.status)
    }

    pub fn run_batch(&mut self, script: &str) -> Result<i32, String> {
        let mut last_status = 0;
        for raw_line in script.lines() {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }

            let result = self.execute_top_level_line(line, true)?;
            for output in result.outputs {
                print!("{output}");
            }
            last_status = result.status;
            if !result.continue_shell || result.status != 0 {
                break;
            }
        }

        Ok(last_status)
    }

    fn execute_top_level_line(
        &mut self,
        line: &str,
        record_history: bool,
    ) -> Result<LineExecution, String> {
        let started_at = SystemTime::now();
        let parsed =
            parser::parse_compound_line_with_env(line, &self.env_vars, self.last_exit_status)?;
        let Some(parsed) = parsed else {
            return Ok(LineExecution {
                outputs: Vec::new(),
                continue_shell: true,
                status: 0,
            });
        };

        match self.execute_parsed_line(parsed) {
            Ok(result) => {
                self.last_exit_status = result.status;
                let duration = started_at.elapsed().unwrap_or_default();
                if record_history {
                    let _ =
                        self.history
                            .record(line.to_string(), started_at, duration, result.status);
                }
                let _ =
                    self.audit
                        .log_command(line.to_string(), started_at, duration, result.status);
                Ok(result)
            }
            Err(error) => {
                self.last_exit_status = 1;
                let duration = started_at.elapsed().unwrap_or_default();
                if record_history {
                    let _ = self
                        .history
                        .record(line.to_string(), started_at, duration, 1);
                }
                let _ = self
                    .audit
                    .log_command(line.to_string(), started_at, duration, 1);
                Err(error)
            }
        }
    }

    fn execute_parsed_line(&mut self, line: ParsedLine) -> Result<LineExecution, String> {
        let mut outputs = Vec::new();
        let mut continue_shell = true;
        let mut last_status = 0;

        for segment in line.segments {
            if should_skip_segment(segment.operator, last_status) {
                continue;
            }

            let result = self.execute_pipeline(segment.pipeline)?;
            if let Some(output) = result.rendered_output {
                outputs.push(output);
            }
            last_status = result.status;

            if !result.continue_shell {
                continue_shell = false;
                break;
            }
        }

        Ok(LineExecution {
            outputs,
            continue_shell,
            status: last_status,
        })
    }

    fn execute_pipeline(&mut self, pipeline: ParsedPipeline) -> Result<PipelineExecution, String> {
        let multiple_commands = pipeline.commands.len() > 1;
        let mut stdin = None::<String>;
        let mut final_output = None;
        let mut continue_shell = true;
        let mut status = 0;
        let registry = builtins::registry()?;

        for command in pipeline.commands {
            let expanded = expand_command_globs(&command, &self.cwd, &self.policy, &registry)?;
            let result = self.execute_command(&expanded, stdin.as_deref(), multiple_commands)?;
            stdin = result.rendered_output.clone();
            final_output = result.rendered_output;
            continue_shell = result.continue_shell;
            status = result.status;

            if !continue_shell {
                break;
            }
        }

        if let Some(redirect) = pipeline.redirect {
            self.apply_redirect(&redirect, final_output.as_deref().unwrap_or(""))?;
            final_output = None;
        }

        Ok(PipelineExecution {
            rendered_output: final_output,
            continue_shell,
            status,
        })
    }

    fn execute_command(
        &mut self,
        command: &ParsedCommand,
        stdin: Option<&str>,
        in_pipeline: bool,
    ) -> Result<CommandExecution, String> {
        match builtins::execute_with_stdin(
            command,
            &mut self.cwd,
            &self.policy,
            self.default_output_mode,
            &mut self.edit_state,
            &mut self.env_vars,
            &mut self.history,
            &mut self.jobs,
            &mut self.audit,
            &mut self.diagnostics,
            stdin,
        )? {
            BuiltinOutcome::Executed {
                outcome,
                output_mode,
                exit_status,
            } => {
                let (continue_shell, output) = match outcome {
                    CommandOutcome::Continue(output) => (true, output),
                    CommandOutcome::Exit(output) => (false, output),
                };

                Ok(CommandExecution {
                    rendered_output: output.render(output_mode)?,
                    continue_shell,
                    status: exit_status,
                })
            }
            BuiltinOutcome::Unhandled => {
                if in_pipeline || stdin.is_some() {
                    return Err(format!(
                        "external command '{}' is not supported inside builtin pipelines",
                        command.program
                    ));
                }

                let status = self.execute_external(command)?;
                Ok(CommandExecution {
                    rendered_output: None,
                    continue_shell: true,
                    status,
                })
            }
        }
    }

    fn apply_redirect(&self, redirect: &ParsedRedirect, content: &str) -> Result<(), String> {
        let path = self
            .policy
            .resolve_path_for_write(self.cwd.as_path(), Some(&redirect.path))?;
        let display_path = self.display_path(&path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                format!("failed to create parent directory for '{display_path}': {error}")
            })?;
        }

        match redirect.mode {
            RedirectMode::Write => fs::write(&path, content.as_bytes())
                .map_err(|error| format!("failed to write '{display_path}': {error}"))?,
            RedirectMode::Append => {
                let mut file = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&path)
                    .map_err(|error| format!("failed to open '{display_path}': {error}"))?;
                file.write_all(content.as_bytes())
                    .map_err(|error| format!("failed to append '{display_path}': {error}"))?;
            }
        }

        Ok(())
    }

    fn execute_external(&self, command: &ParsedCommand) -> Result<i32, String> {
        if !self.policy.command_allowed(&command.program) {
            return Err(format!(
                "external command '{}' is blocked by policy; set TSH_ALLOW_EXTERNAL to opt in",
                command.program
            ));
        }

        let status = Command::new(&command.program)
            .args(&command.args)
            .current_dir(&self.cwd)
            .env_clear()
            .envs(&self.env_vars)
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .status()
            .map_err(|error| format!("failed to run '{}': {error}", command.program))?;

        Ok(status.code().unwrap_or(1))
    }

    fn display_path(&self, path: &Path) -> String {
        match path.strip_prefix(self.policy.workspace_root()) {
            Ok(relative) if relative.as_os_str().is_empty() => "/".to_string(),
            Ok(relative) => format!("/{}", relative.to_string_lossy().replace('\\', "/")),
            Err(_) => display_path(path),
        }
    }

    #[cfg(test)]
    fn execute_line_for_test(&mut self, line: &str) -> Result<LineExecution, String> {
        self.execute_top_level_line(line, true)
    }
}

fn should_skip_segment(operator: Option<ControlOperator>, last_status: i32) -> bool {
    match operator {
        None | Some(ControlOperator::Always) => false,
        Some(ControlOperator::And) => last_status != 0,
        Some(ControlOperator::Or) => last_status == 0,
    }
}

#[cfg(test)]
mod tests {
    use super::Shell;
    use crate::capability::CapabilityPolicy;
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
        time::{SystemTime, UNIX_EPOCH},
    };

    static TEST_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TestDirs {
        base: PathBuf,
        root: PathBuf,
    }

    impl TestDirs {
        fn new() -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system time should be after epoch")
                .as_nanos();
            let counter = TEST_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
            let base = std::env::temp_dir().join(format!("tsh-shell-{nonce}-{counter}"));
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

    fn canonical(path: &std::path::Path) -> PathBuf {
        path.canonicalize().expect("path should canonicalize")
    }

    fn shell_for(root: &std::path::Path) -> Shell {
        let root = canonical(root);
        let policy = CapabilityPolicy::from_env(root.clone());
        Shell::new(root, policy).expect("shell should be created")
    }

    #[test]
    fn executes_builtin_pipelines() {
        let dirs = TestDirs::new();
        let mut shell = shell_for(&dirs.root);
        let result = shell
            .execute_line_for_test("echo \"alpha\\nbeta\" | wc -l")
            .expect("pipeline should succeed");
        assert_eq!(result.status, 0);
        assert_eq!(result.outputs.len(), 1);
        assert!(result.outputs[0].contains("2  stdin"));
    }

    #[test]
    fn short_circuits_and_and_or_operators() {
        let dirs = TestDirs::new();
        let mut shell = shell_for(&dirs.root);
        shell
            .execute_line_for_test("missing && echo nope")
            .expect_err("unknown command should fail");

        let result = shell
            .execute_line_for_test("echo ok || echo nope; echo done")
            .expect("line should succeed");
        assert_eq!(result.outputs.len(), 2);
        assert!(result.outputs[0].contains("ok"));
        assert!(result.outputs[1].contains("done"));
    }

    #[test]
    fn test_builtin_controls_and_or_flow() {
        let dirs = TestDirs::new();
        let mut shell = shell_for(&dirs.root);
        let result = shell
            .execute_line_for_test("test -n value && echo ok; test -z value || echo fallback")
            .expect("test control flow should succeed");
        assert_eq!(
            result.outputs,
            vec!["ok\n".to_string(), "fallback\n".to_string()]
        );
    }

    #[test]
    fn commands_that_ignore_stdin_report_it() {
        let dirs = TestDirs::new();
        let mut shell = shell_for(&dirs.root);
        let error = shell
            .execute_line_for_test("echo hi | find .")
            .expect_err("find should reject unused stdin");
        assert!(error.contains("unused stdin"));
    }

    #[test]
    fn redirects_and_appends_builtin_output() {
        let dirs = TestDirs::new();
        let mut shell = shell_for(&dirs.root);
        shell
            .execute_line_for_test("echo first > out.txt")
            .expect("write redirection should succeed");
        shell
            .execute_line_for_test("echo second >> out.txt")
            .expect("append redirection should succeed");
        let content =
            fs::read_to_string(dirs.root.join("out.txt")).expect("redirect output should exist");
        assert_eq!(content, "first\nsecond\n");
    }

    #[test]
    fn expands_globs_before_running_builtins() {
        let dirs = TestDirs::new();
        fs::create_dir_all(dirs.root.join("src")).expect("src dir should exist");
        fs::write(dirs.root.join("src").join("a.rs"), "aaa\n").expect("first fixture");
        fs::write(dirs.root.join("src").join("b.rs"), "bbb\n").expect("second fixture");
        let mut shell = shell_for(&dirs.root);

        let result = shell
            .execute_line_for_test("cat src/*.rs")
            .expect("glob expansion should succeed");

        assert_eq!(result.outputs.len(), 1);
        assert_eq!(result.outputs[0], "aaa\nbbb\n");
    }

    #[test]
    fn expands_recursive_globs_before_running_builtins() {
        let dirs = TestDirs::new();
        fs::create_dir_all(dirs.root.join("src").join("nested")).expect("nested dir should exist");
        fs::write(dirs.root.join("src").join("nested").join("a.rs"), "aaa\n")
            .expect("fixture should be written");
        let mut shell = shell_for(&dirs.root);

        let result = shell
            .execute_line_for_test("cat **/*.rs")
            .expect("recursive glob expansion should succeed");

        assert_eq!(result.outputs.len(), 1);
        assert_eq!(result.outputs[0], "aaa\n");
    }

    #[test]
    fn reports_empty_glob_matches_consistently() {
        let dirs = TestDirs::new();
        let mut shell = shell_for(&dirs.root);
        let error = shell
            .execute_line_for_test("cat src/*.rs")
            .expect_err("empty globs should fail");
        assert!(error.contains("matched no paths"));
    }

    #[test]
    fn expands_session_variables_and_last_exit_status() {
        let dirs = TestDirs::new();
        let mut shell = shell_for(&dirs.root);
        shell
            .execute_line_for_test("env FOO bar")
            .expect("env set should succeed");
        let result = shell
            .execute_line_for_test("echo $FOO $?")
            .expect("variable expansion should succeed");
        assert_eq!(result.outputs, vec!["bar 0\n".to_string()]);
    }

    #[test]
    fn records_top_level_history_entries() {
        let dirs = TestDirs::new();
        let mut shell = shell_for(&dirs.root);
        shell
            .execute_line_for_test("echo one")
            .expect("first command should succeed");
        shell
            .execute_line_for_test("echo two")
            .expect("second command should succeed");
        assert_eq!(shell.history.entries().len(), 2);
        assert_eq!(shell.history.entries()[0].command, "echo one");
        assert_eq!(shell.history.entries()[1].command, "echo two");
    }

    #[test]
    fn batch_stops_on_first_non_zero_status() {
        let dirs = TestDirs::new();
        let mut shell = shell_for(&dirs.root);
        let status = shell
            .run_batch("echo one\ntest left = right\necho two\n")
            .expect("batch should execute");
        assert_eq!(status, 1);
        assert_eq!(shell.history.entries().len(), 2);
        assert_eq!(shell.history.entries()[1].command, "test left = right");
    }

    #[test]
    fn writes_audit_entries_for_top_level_commands() {
        let dirs = TestDirs::new();
        let mut shell = shell_for(&dirs.root);
        shell.run_command("echo audit").expect("command should run");
        let content =
            fs::read_to_string(shell.audit.path()).expect("audit log should be written to disk");
        assert!(content.contains("\"event\":\"command\""));
        assert!(content.contains("\"command\":\"echo audit\""));
    }
}
