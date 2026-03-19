carguse crate::{
    audit::{AuditEntry, format_timestamp},
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    output::{Output, OutputRecord, OutputValue},
    process::{ProcessRequest, ProcessResult, parse_env_overrides, parse_timeout_arg, run_process},
    typed_args::ArgType,
};
use std::{
    collections::HashMap,
    thread,
    time::{Duration, SystemTime},
};

pub(crate) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(RunCommand))?;
    registry.register(Box::new(SpawnCommand))?;
    registry.register(Box::new(JobsCommand))?;
    registry.register(Box::new(WaitCommand))?;
    registry.register(Box::new(KillCommand))?;
    registry.register(Box::new(CaptureCommand))?;
    registry.register(Box::new(TimeoutCommand))?;
    registry.register(Box::new(SleepCommand))?;
    Ok(())
}

pub(crate) fn build_process_request(
    ctx: &CommandContext<'_>,
    program: String,
    args: Vec<String>,
    timeout_raw: Option<&str>,
    default_timeout: Duration,
    stdin: Option<String>,
) -> Result<ProcessRequest, String> {
    let cwd = match ctx.args.string("cwd") {
        Some(raw) => ctx
            .policy
            .resolve_existing_path(ctx.cwd.as_path(), Some(raw))?,
        None => ctx.cwd.clone(),
    };
    let env_overrides = ctx
        .args
        .string("env")
        .map(|value| parse_env_overrides(&[value]))
        .transpose()?
        .unwrap_or_else(HashMap::new);

    Ok(ProcessRequest {
        program,
        args,
        cwd,
        env_overrides,
        timeout: parse_timeout_arg(timeout_raw, default_timeout, "timeout")?,
        stdin,
    })
}

pub(crate) fn process_result_output(
    mode: crate::output::OutputMode,
    result: &ProcessResult,
) -> Output {
    if mode == crate::output::OutputMode::Text {
        let mut lines = vec![format!(
            "{} finished (exit {}, {}ms{})",
            result.program,
            result.exit_code,
            result.duration_ms,
            if result.timed_out {
                ", timed out"
            } else if result.killed {
                ", killed"
            } else {
                ""
            }
        )];
        if !result.stdout.is_empty() {
            lines.push(result.stdout.trim_end_matches('\n').to_string());
        }
        if !result.stderr.is_empty() {
            lines.push(result.stderr.trim_end_matches('\n').to_string());
        }
        return Output::text(format!("{}\n", lines.join("\n")));
    }

    let mut root = OutputRecord::new();
    root.insert(
        "program".to_string(),
        OutputValue::from(result.program.clone()),
    );
    root.insert(
        "args".to_string(),
        OutputValue::Array(result.args.iter().cloned().map(OutputValue::from).collect()),
    );
    root.insert(
        "exit_code".to_string(),
        OutputValue::Integer(i64::from(result.exit_code)),
    );
    root.insert(
        "stdout".to_string(),
        OutputValue::from(result.stdout.clone()),
    );
    root.insert(
        "stderr".to_string(),
        OutputValue::from(result.stderr.clone()),
    );
    root.insert(
        "duration_ms".to_string(),
        OutputValue::Integer(i64::try_from(result.duration_ms).unwrap_or(i64::MAX)),
    );
    root.insert("timed_out".to_string(), OutputValue::Bool(result.timed_out));
    root.insert("killed".to_string(), OutputValue::Bool(result.killed));
    Output::Value(OutputValue::from(root))
}

pub(crate) fn log_process_result(
    ctx: &mut CommandContext<'_>,
    run_id: String,
    started_at: SystemTime,
    result: &ProcessResult,
) -> Result<(), String> {
    ctx.diagnostics
        .ingest_process_result(ctx.policy, &run_id, result);
    ctx.audit.log_process(AuditEntry {
        ts: format_timestamp(started_at)?,
        event: "process".to_string(),
        command: None,
        args: result.args.clone(),
        exit_code: Some(result.exit_code),
        duration_ms: Some(result.duration_ms),
        program: Some(result.program.clone()),
        status: Some(result.status_label.clone()),
        run_id: Some(run_id),
    })
}

struct RunCommand;
struct SpawnCommand;
struct JobsCommand;
struct WaitCommand;
struct KillCommand;
struct CaptureCommand;
struct TimeoutCommand;
struct SleepCommand;

impl Command for RunCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("run", "run an external command synchronously")
            .with_positionals(vec![
                PositionalArg::required("program", ArgType::String, "program name"),
                PositionalArg::remaining("args", ArgType::String, "program args"),
            ])
            .with_flags(vec![
                FlagArg::value("timeout", None, ArgType::String, "timeout such as 30s"),
                FlagArg::value("env", None, ArgType::String, "extra env override KEY=VALUE"),
                FlagArg::value("cwd", None, ArgType::Path, "working directory"),
                FlagArg::value("stdin", None, ArgType::String, "stdin payload"),
            ])
            .with_examples(vec!["run cargo check", "run cargo test --timeout 5m"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let program = ctx
            .args
            .string("program")
            .expect("typed args guarantee program")
            .to_string();
        let args = ctx
            .args
            .strings("args")
            .unwrap_or_default()
            .into_iter()
            .map(ToOwned::to_owned)
            .collect::<Vec<_>>();
        let request = build_process_request(
            ctx,
            program,
            args,
            ctx.args.string("timeout"),
            ctx.policy.limits().run_timeout,
            ctx.args.string("stdin").map(ToOwned::to_owned),
        )?;
        let started_at = SystemTime::now();
        let run_id = ctx.audit.next_run_id();
        let result = run_process(ctx.policy, ctx.env_vars, request)?;
        ctx.exit_status = result.exit_code;
        log_process_result(ctx, run_id, started_at, &result)?;
        Ok(CommandOutcome::Continue(process_result_output(
            ctx.output_mode,
            &result,
        )))
    }
}

impl Command for SpawnCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("spawn", "start an external command in the background")
            .with_positionals(vec![
                PositionalArg::required("program", ArgType::String, "program name"),
                PositionalArg::remaining("args", ArgType::String, "program args"),
            ])
            .with_flags(vec![
                FlagArg::value("timeout", None, ArgType::String, "timeout such as 5m"),
                FlagArg::value("env", None, ArgType::String, "extra env override KEY=VALUE"),
                FlagArg::value("cwd", None, ArgType::Path, "working directory"),
                FlagArg::value("tag", None, ArgType::String, "friendly job tag"),
            ])
            .with_examples(vec!["spawn cargo build --tag build"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let program = ctx
            .args
            .string("program")
            .expect("typed args guarantee program")
            .to_string();
        let args = ctx
            .args
            .strings("args")
            .unwrap_or_default()
            .into_iter()
            .map(ToOwned::to_owned)
            .collect::<Vec<_>>();
        let request = build_process_request(
            ctx,
            program,
            args,
            ctx.args.string("timeout"),
            ctx.policy.limits().spawn_timeout,
            None,
        )?;
        let snapshot = ctx.jobs.spawn(
            ctx.policy,
            ctx.env_vars,
            request,
            ctx.args.string("tag").map(ToOwned::to_owned),
        )?;

        if ctx.output_mode == crate::output::OutputMode::Text {
            return Ok(CommandOutcome::Continue(Output::text(format!(
                "spawned job #{} (pid {}): {}{}\n",
                snapshot.job_id,
                snapshot.pid.unwrap_or_default(),
                snapshot.program,
                snapshot
                    .tag
                    .as_ref()
                    .map(|tag| format!(" [tag: {tag}]"))
                    .unwrap_or_default()
            ))));
        }

        let mut root = OutputRecord::new();
        root.insert(
            "job_id".to_string(),
            OutputValue::Integer(i64::try_from(snapshot.job_id).unwrap_or(i64::MAX)),
        );
        root.insert(
            "pid".to_string(),
            snapshot
                .pid
                .map(|pid| OutputValue::Integer(i64::from(pid)))
                .unwrap_or(OutputValue::Null),
        );
        root.insert("program".to_string(), OutputValue::from(snapshot.program));
        root.insert(
            "args".to_string(),
            OutputValue::Array(snapshot.args.into_iter().map(OutputValue::from).collect()),
        );
        root.insert(
            "tag".to_string(),
            snapshot
                .tag
                .map(OutputValue::from)
                .unwrap_or(OutputValue::Null),
        );
        Ok(CommandOutcome::Continue(Output::Value(OutputValue::from(
            root,
        ))))
    }
}

impl Command for JobsCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("jobs", "list background jobs")
            .with_flags(vec![FlagArg::switch("all", None, "include completed jobs")])
            .with_examples(vec!["jobs", "jobs --all"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let jobs = ctx.jobs.list(ctx.args.flag_enabled("all"), ctx.policy)?;
        if ctx.output_mode == crate::output::OutputMode::Text {
            let text = jobs
                .iter()
                .map(|job| {
                    format!(
                        "#{}  {:<8} {:<6} {:<20} {}{}",
                        job.job_id,
                        job.exit_code
                            .map(|exit_code| format!("{}({exit_code})", job.status))
                            .unwrap_or_else(|| job.status.clone()),
                        job.pid
                            .map(|pid| pid.to_string())
                            .unwrap_or_else(|| "-".to_string()),
                        format!("{} {}", job.program, job.args.join(" ")).trim(),
                        job.tag
                            .as_ref()
                            .map(|tag| format!("[{tag}]"))
                            .unwrap_or_default(),
                        if job.elapsed_ms > 0 {
                            format!(" {}ms", job.elapsed_ms)
                        } else {
                            String::new()
                        }
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            return Ok(CommandOutcome::Continue(Output::text(format!("{text}\n"))));
        }

        let rows = jobs
            .into_iter()
            .map(|job| {
                let mut row = OutputRecord::new();
                row.insert(
                    "job_id".to_string(),
                    OutputValue::Integer(i64::try_from(job.job_id).unwrap_or(i64::MAX)),
                );
                row.insert("status".to_string(), OutputValue::from(job.status));
                row.insert(
                    "pid".to_string(),
                    job.pid
                        .map(|pid| OutputValue::Integer(i64::from(pid)))
                        .unwrap_or(OutputValue::Null),
                );
                row.insert("program".to_string(), OutputValue::from(job.program));
                row.insert(
                    "args".to_string(),
                    OutputValue::Array(job.args.into_iter().map(OutputValue::from).collect()),
                );
                row.insert(
                    "tag".to_string(),
                    job.tag.map(OutputValue::from).unwrap_or(OutputValue::Null),
                );
                row.insert(
                    "elapsed_ms".to_string(),
                    OutputValue::Integer(i64::try_from(job.elapsed_ms).unwrap_or(i64::MAX)),
                );
                row.insert(
                    "exit_code".to_string(),
                    job.exit_code
                        .map(|exit_code| OutputValue::Integer(i64::from(exit_code)))
                        .unwrap_or(OutputValue::Null),
                );
                row
            })
            .collect::<Vec<_>>();
        Ok(CommandOutcome::Continue(Output::Table(rows)))
    }
}

impl Command for WaitCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("wait", "wait for a background job to finish")
            .with_positionals(vec![PositionalArg::required("id", ArgType::Int, "job id")])
            .with_flags(vec![FlagArg::value(
                "timeout",
                None,
                ArgType::String,
                "wait timeout such as 5m",
            )])
            .with_examples(vec!["wait 1", "wait 1 --timeout 10m"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let job_id = parse_job_id(ctx.args.int("id").expect("typed args guarantee id"))?;
        let timeout = parse_timeout_arg(
            ctx.args.string("timeout"),
            ctx.policy.limits().spawn_timeout,
            "timeout",
        )?;
        let started_at = SystemTime::now();
        let run_id = ctx.audit.next_run_id();
        let result = ctx.jobs.wait(job_id, timeout, ctx.policy)?;
        ctx.exit_status = result.exit_code;
        log_process_result(ctx, run_id, started_at, &result)?;
        Ok(CommandOutcome::Continue(process_result_output(
            ctx.output_mode,
            &result,
        )))
    }
}

impl Command for KillCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("kill", "terminate a background job")
            .with_positionals(vec![PositionalArg::required("id", ArgType::Int, "job id")])
            .with_flags(vec![FlagArg::value(
                "signal",
                None,
                ArgType::Enum(&["INT", "TERM", "KILL"]),
                "signal to send",
            )])
            .with_examples(vec!["kill 1", "kill 1 --signal KILL"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let job_id = parse_job_id(ctx.args.int("id").expect("typed args guarantee id"))?;
        let snapshot = ctx.jobs.kill(job_id, ctx.policy)?;
        let started_at = SystemTime::now();
        let run_id = ctx.audit.next_run_id();
        if let Ok(result) = ctx.jobs.wait(job_id, Duration::from_secs(0), ctx.policy) {
            log_process_result(ctx, run_id, started_at, &result)?;
        }
        if ctx.output_mode == crate::output::OutputMode::Text {
            return Ok(CommandOutcome::Continue(Output::text(format!(
                "killed job #{} ({})\n",
                snapshot.job_id, snapshot.program
            ))));
        }

        let mut root = OutputRecord::new();
        root.insert(
            "job_id".to_string(),
            OutputValue::Integer(i64::try_from(snapshot.job_id).unwrap_or(i64::MAX)),
        );
        root.insert(
            "signal".to_string(),
            OutputValue::from(ctx.args.string("signal").unwrap_or("TERM")),
        );
        root.insert("program".to_string(), OutputValue::from(snapshot.program));
        root.insert("killed".to_string(), OutputValue::Bool(true));
        Ok(CommandOutcome::Continue(Output::Value(OutputValue::from(
            root,
        ))))
    }
}

impl Command for CaptureCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("capture", "run a command and return stdout")
            .with_positionals(vec![
                PositionalArg::required("program", ArgType::String, "program name"),
                PositionalArg::remaining("args", ArgType::String, "program args"),
            ])
            .with_flags(vec![
                FlagArg::value("timeout", None, ArgType::String, "timeout such as 30s"),
                FlagArg::switch("split-lines", None, "return stdout as a list of lines"),
                FlagArg::switch("trim", None, "trim surrounding whitespace"),
            ])
            .with_examples(vec![
                "capture rustc --version",
                "capture git log --split-lines",
            ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let program = ctx
            .args
            .string("program")
            .expect("typed args guarantee program")
            .to_string();
        let args = ctx
            .args
            .strings("args")
            .unwrap_or_default()
            .into_iter()
            .map(ToOwned::to_owned)
            .collect::<Vec<_>>();
        let request = ProcessRequest {
            program,
            args,
            cwd: ctx.cwd.clone(),
            env_overrides: HashMap::new(),
            timeout: parse_timeout_arg(
                ctx.args.string("timeout"),
                ctx.policy.limits().run_timeout,
                "timeout",
            )?,
            stdin: None,
        };
        let started_at = SystemTime::now();
        let run_id = ctx.audit.next_run_id();
        let mut result = run_process(ctx.policy, ctx.env_vars, request)?;
        if ctx.args.flag_enabled("trim") {
            result.stdout = result.stdout.trim().to_string();
        }
        ctx.exit_status = result.exit_code;
        log_process_result(ctx, run_id, started_at, &result)?;

        if ctx.args.flag_enabled("split-lines") {
            let lines = result
                .stdout
                .lines()
                .map(|line| line.to_string())
                .collect::<Vec<_>>();
            if ctx.output_mode == crate::output::OutputMode::Text {
                return Ok(CommandOutcome::Continue(Output::text(format!(
                    "{}\n",
                    lines.join("\n")
                ))));
            }
            let mut root = OutputRecord::new();
            root.insert(
                "lines".to_string(),
                OutputValue::Array(lines.into_iter().map(OutputValue::from).collect()),
            );
            return Ok(CommandOutcome::Continue(Output::Value(OutputValue::from(
                root,
            ))));
        }

        if ctx.output_mode == crate::output::OutputMode::Text {
            return Ok(CommandOutcome::Continue(Output::text(format!(
                "{}\n",
                result.stdout
            ))));
        }
        let mut root = OutputRecord::new();
        root.insert("stdout".to_string(), OutputValue::from(result.stdout));
        Ok(CommandOutcome::Continue(Output::Value(OutputValue::from(
            root,
        ))))
    }
}

impl Command for TimeoutCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("timeout", "run a command with an explicit timeout")
            .with_positionals(vec![
                PositionalArg::required("duration", ArgType::String, "timeout such as 30s"),
                PositionalArg::required("program", ArgType::String, "program name"),
                PositionalArg::remaining("args", ArgType::String, "program args"),
            ])
            .with_examples(vec!["timeout 30s cargo build"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let program = ctx
            .args
            .string("program")
            .expect("typed args guarantee program")
            .to_string();
        let args = ctx
            .args
            .strings("args")
            .unwrap_or_default()
            .into_iter()
            .map(ToOwned::to_owned)
            .collect::<Vec<_>>();
        let request = ProcessRequest {
            program,
            args,
            cwd: ctx.cwd.clone(),
            env_overrides: HashMap::new(),
            timeout: parse_timeout_arg(
                ctx.args.string("duration"),
                ctx.policy.limits().run_timeout,
                "duration",
            )?,
            stdin: None,
        };
        let started_at = SystemTime::now();
        let run_id = ctx.audit.next_run_id();
        let result = run_process(ctx.policy, ctx.env_vars, request)?;
        ctx.exit_status = result.exit_code;
        log_process_result(ctx, run_id, started_at, &result)?;
        Ok(CommandOutcome::Continue(process_result_output(
            ctx.output_mode,
            &result,
        )))
    }
}

impl Command for SleepCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("sleep", "pause the current execution flow")
            .with_positionals(vec![PositionalArg::required(
                "duration",
                ArgType::String,
                "duration such as 500ms or 2s",
            )])
            .with_examples(vec!["sleep 500ms"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let duration = parse_timeout_arg(
            ctx.args.string("duration"),
            Duration::from_secs(0),
            "duration",
        )?;
        thread::sleep(duration);
        if ctx.output_mode == crate::output::OutputMode::Text {
            return Ok(CommandOutcome::Continue(Output::text(format!(
                "slept {}ms\n",
                duration.as_millis()
            ))));
        }
        let mut root = OutputRecord::new();
        root.insert(
            "slept_ms".to_string(),
            OutputValue::Integer(i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)),
        );
        Ok(CommandOutcome::Continue(Output::Value(OutputValue::from(
            root,
        ))))
    }
}

fn parse_job_id(value: i64) -> Result<u64, String> {
    if value <= 0 {
        return Err("job id must be a positive integer".to_string());
    }
    u64::try_from(value).map_err(|_| "job id is too large".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        audit::AuditLogger,
        builtins::test_support::{TestDirs, canonical},
        builtins::{BuiltinOutcome, execute_with_stdin},
        diagnostics::DiagnosticsStore,
        edit_state::EditState,
        history::HistoryStore,
        job_manager::JobManager,
        output::OutputMode,
        parser::ParsedCommand,
    };
    use std::{collections::HashMap, fs, path::PathBuf};

    struct Harness {
        _dirs: TestDirs,
        cwd: PathBuf,
        policy: crate::capability::CapabilityPolicy,
        edit_state: EditState,
        env_vars: HashMap<String, String>,
        history: HistoryStore,
        jobs: JobManager,
        audit: AuditLogger,
        diagnostics: DiagnosticsStore,
    }

    impl Harness {
        fn new(programs: &[&str]) -> Self {
            let dirs = TestDirs::new();
            fs::write(
                dirs.root.join(".tsh-policy.toml"),
                format!(
                    "[external]\nallow = [{}]\n",
                    programs
                        .iter()
                        .map(|program| format!("\"{program}\""))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )
            .expect("policy file should be written");
            let cwd = canonical(&dirs.root);
            let policy = crate::capability::CapabilityPolicy::load(cwd.clone()).expect("policy");
            let audit = AuditLogger::new(policy.workspace_root());
            Self {
                _dirs: dirs,
                cwd,
                policy,
                edit_state: EditState::new(),
                env_vars: HashMap::new(),
                history: HistoryStore::new(),
                jobs: JobManager::new(),
                audit,
                diagnostics: DiagnosticsStore::new(),
            }
        }

        fn execute(
            &mut self,
            command: ParsedCommand,
            output_mode: OutputMode,
        ) -> Result<BuiltinOutcome, String> {
            execute_with_stdin(
                &command,
                &mut self.cwd,
                &self.policy,
                output_mode,
                &mut self.edit_state,
                &mut self.env_vars,
                &mut self.history,
                &mut self.jobs,
                &mut self.audit,
                &mut self.diagnostics,
                None,
            )
        }
    }

    #[cfg(windows)]
    fn echo_command(text: &str) -> (String, Vec<String>) {
        (
            "cmd".to_string(),
            vec!["/C".to_string(), format!("echo {text}")],
        )
    }

    #[cfg(not(windows))]
    fn echo_command(text: &str) -> (String, Vec<String>) {
        (
            "sh".to_string(),
            vec!["-lc".to_string(), format!("printf '{text}\\n'")],
        )
    }

    #[cfg(windows)]
    fn sleep_command(seconds: u64) -> (String, Vec<String>) {
        (
            "cmd".to_string(),
            vec![
                "/C".to_string(),
                format!("ping -n {} 127.0.0.1 > nul & echo done", seconds + 1),
            ],
        )
    }

    #[cfg(not(windows))]
    fn sleep_command(seconds: u64) -> (String, Vec<String>) {
        (
            "sh".to_string(),
            vec![
                "-lc".to_string(),
                format!("sleep {seconds}; printf done\\n"),
            ],
        )
    }

    #[test]
    fn run_executes_allowed_programs() {
        #[cfg(windows)]
        let mut harness = Harness::new(&["cmd"]);
        #[cfg(not(windows))]
        let mut harness = Harness::new(&["sh"]);
        let (program, args) = echo_command("hello");
        let outcome = harness
            .execute(
                ParsedCommand {
                    program: "run".to_string(),
                    args: std::iter::once(program).chain(args).collect(),
                },
                OutputMode::Text,
            )
            .expect("run should succeed");

        match outcome {
            BuiltinOutcome::Executed { exit_status, .. } => assert_eq!(exit_status, 0),
            _ => panic!("run should be handled"),
        }
    }

    #[test]
    fn spawn_wait_and_kill_manage_jobs() {
        #[cfg(windows)]
        let mut harness = Harness::new(&["cmd"]);
        #[cfg(not(windows))]
        let mut harness = Harness::new(&["sh"]);

        let (program, args) = echo_command("background");
        let spawn = harness
            .execute(
                ParsedCommand {
                    program: "spawn".to_string(),
                    args: std::iter::once(program).chain(args).collect(),
                },
                OutputMode::Json,
            )
            .expect("spawn should succeed");
        let job_id = match spawn {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(value)),
                ..
            } => match value {
                OutputValue::Object(fields) => match fields.get("job_id") {
                    Some(OutputValue::Integer(id)) => *id,
                    _ => panic!("spawn should return a job id"),
                },
                _ => panic!("spawn should return structured output"),
            },
            _ => panic!("spawn should be handled"),
        };

        let wait = harness
            .execute(
                ParsedCommand {
                    program: "wait".to_string(),
                    args: vec![job_id.to_string()],
                },
                OutputMode::Text,
            )
            .expect("wait should succeed");
        match wait {
            BuiltinOutcome::Executed { exit_status, .. } => assert_eq!(exit_status, 0),
            _ => panic!("wait should be handled"),
        }

        let (program, args) = sleep_command(2);
        let spawn = harness
            .execute(
                ParsedCommand {
                    program: "spawn".to_string(),
                    args: std::iter::once(program).chain(args).collect(),
                },
                OutputMode::Json,
            )
            .expect("spawn should succeed");
        let job_id = match spawn {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(value)),
                ..
            } => match value {
                OutputValue::Object(fields) => match fields.get("job_id") {
                    Some(OutputValue::Integer(id)) => *id,
                    _ => panic!("spawn should return a job id"),
                },
                _ => panic!("spawn should return structured output"),
            },
            _ => panic!("spawn should be handled"),
        };

        let kill = harness
            .execute(
                ParsedCommand {
                    program: "kill".to_string(),
                    args: vec![job_id.to_string()],
                },
                OutputMode::Text,
            )
            .expect("kill should succeed");
        match kill {
            BuiltinOutcome::Executed { .. } => {}
            _ => panic!("kill should be handled"),
        }
    }
}
