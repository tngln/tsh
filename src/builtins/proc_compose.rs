use crate::{
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    output::{Output, OutputRecord, OutputValue},
    process::{ProcessRequest, ProcessResult, parse_timeout_arg, run_process},
    typed_args::ArgType,
};
use std::{collections::HashMap, thread, time::Duration};

use super::process::{log_process_result, process_result_output};

pub(crate) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(PipeCommand))?;
    registry.register(Box::new(ParallelCommand))?;
    registry.register(Box::new(RetryCommand))?;
    Ok(())
}

struct PipeCommand;
struct ParallelCommand;
struct RetryCommand;

impl Command for PipeCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("pipe", "compose external commands via stdout/stdin piping")
            .with_positionals(vec![PositionalArg::remaining(
                "commands",
                ArgType::String,
                "commands separated by --",
            )])
            .with_flags(vec![FlagArg::value(
                "timeout",
                None,
                ArgType::String,
                "per-stage timeout such as 30s",
            )])
            .with_examples(vec!["pipe cargo check --message-format=json -- grep error"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let stages = split_stage_commands(
            &ctx.args
                .strings("commands")
                .unwrap_or_default()
                .into_iter()
                .map(ToOwned::to_owned)
                .collect::<Vec<_>>(),
        )?;
        if stages.len() < 2 {
            return Err("pipe requires at least two commands separated by --".to_string());
        }

        let timeout = parse_timeout_arg(
            ctx.args.string("timeout"),
            ctx.policy.limits().run_timeout,
            "timeout",
        )?;
        let mut stdin = None::<String>;
        let mut final_result = None;
        let started_at = std::time::SystemTime::now();
        for stage in stages {
            let request = ProcessRequest {
                program: stage[0].clone(),
                args: stage[1..].to_vec(),
                cwd: ctx.cwd.clone(),
                env_overrides: HashMap::new(),
                timeout,
                stdin,
            };
            let result = run_process(ctx.policy, ctx.env_vars, request)?;
            stdin = Some(result.stdout.clone());
            ctx.exit_status = result.exit_code;
            final_result = Some(result);
        }
        let final_result = final_result.expect("pipe should produce a final stage");
        let run_id = ctx.audit.next_run_id();
        log_process_result(ctx, run_id, started_at, &final_result)?;
        Ok(CommandOutcome::Continue(process_result_output(
            ctx.output_mode,
            &final_result,
        )))
    }
}

impl Command for ParallelCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("parallel", "run multiple external commands")
            .with_positionals(vec![PositionalArg::remaining(
                "commands",
                ArgType::String,
                "commands separated by --",
            )])
            .with_flags(vec![
                FlagArg::value(
                    "max-jobs",
                    Some('j'),
                    ArgType::Int,
                    "maximum concurrent jobs",
                ),
                FlagArg::switch("fail-fast", None, "stop on the first failure"),
                FlagArg::value("timeout", None, ArgType::String, "per-command timeout"),
            ])
            .with_examples(vec!["parallel cargo check -- cargo test"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let commands = split_stage_commands(
            &ctx.args
                .strings("commands")
                .unwrap_or_default()
                .into_iter()
                .map(ToOwned::to_owned)
                .collect::<Vec<_>>(),
        )?;
        if commands.is_empty() {
            return Err("parallel requires at least one command".to_string());
        }

        let max_jobs = ctx
            .args
            .int("max-jobs")
            .map(|value| usize::try_from(value).map_err(|_| "max-jobs is too large".to_string()))
            .transpose()?
            .unwrap_or(ctx.policy.limits().max_concurrent)
            .min(ctx.policy.limits().max_concurrent)
            .max(1);
        let timeout = parse_timeout_arg(
            ctx.args.string("timeout"),
            ctx.policy.limits().spawn_timeout,
            "timeout",
        )?;

        let mut results = Vec::new();
        let started_at = std::time::SystemTime::now();
        let mut index = 0usize;
        while index < commands.len() {
            let chunk = &commands[index..commands.len().min(index + max_jobs)];
            let mut handles = Vec::new();
            for command in chunk {
                let policy = ctx.policy.clone();
                let env = ctx.env_vars.clone();
                let request = ProcessRequest {
                    program: command[0].clone(),
                    args: command[1..].to_vec(),
                    cwd: ctx.cwd.clone(),
                    env_overrides: HashMap::new(),
                    timeout,
                    stdin: None,
                };
                handles.push(thread::spawn(move || run_process(&policy, &env, request)));
            }
            for handle in handles {
                let result = handle
                    .join()
                    .map_err(|_| "parallel worker thread panicked".to_string())??;
                if ctx.args.flag_enabled("fail-fast") && result.exit_code != 0 {
                    ctx.exit_status = result.exit_code;
                    results.push(result);
                    let last = results.last().expect("parallel should have a last result");
                    let run_id = ctx.audit.next_run_id();
                    log_process_result(ctx, run_id, started_at, last)?;
                    return Ok(CommandOutcome::Continue(render_parallel_output(
                        ctx.output_mode,
                        &results,
                    )));
                }
                results.push(result);
            }
            index += max_jobs;
        }

        ctx.exit_status = results
            .iter()
            .find(|result| result.exit_code != 0)
            .map(|result| result.exit_code)
            .unwrap_or(0);
        if let Some(last) = results.last() {
            let run_id = ctx.audit.next_run_id();
            log_process_result(ctx, run_id, started_at, last)?;
        }
        Ok(CommandOutcome::Continue(render_parallel_output(
            ctx.output_mode,
            &results,
        )))
    }
}

impl Command for RetryCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("retry", "retry an external command until it succeeds")
            .with_positionals(vec![
                PositionalArg::required("program", ArgType::String, "program name"),
                PositionalArg::remaining("args", ArgType::String, "program args"),
            ])
            .with_flags(vec![
                FlagArg::value("attempts", Some('n'), ArgType::Int, "total attempts"),
                FlagArg::value("delay", None, ArgType::String, "delay between attempts"),
                FlagArg::value(
                    "backoff",
                    None,
                    ArgType::Enum(&["linear", "exp"]),
                    "retry backoff strategy",
                ),
                FlagArg::value("timeout", None, ArgType::String, "per-attempt timeout"),
            ])
            .with_examples(vec!["retry cargo test --attempts 3"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let attempts = ctx.args.int("attempts").unwrap_or(1);
        if attempts <= 0 {
            return Err("attempts must be a positive integer".to_string());
        }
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
        let delay = parse_timeout_arg(ctx.args.string("delay"), Duration::from_secs(1), "delay")?;
        let timeout = parse_timeout_arg(
            ctx.args.string("timeout"),
            ctx.policy.limits().run_timeout,
            "timeout",
        )?;
        let backoff = ctx.args.string("backoff").unwrap_or("linear");
        let mut history = Vec::new();
        let started_at = std::time::SystemTime::now();

        for attempt in 1..=attempts {
            let request = ProcessRequest {
                program: program.clone(),
                args: args.clone(),
                cwd: ctx.cwd.clone(),
                env_overrides: HashMap::new(),
                timeout,
                stdin: None,
            };
            let result = run_process(ctx.policy, ctx.env_vars, request)?;
            let exit_code = result.exit_code;
            history.push(result.clone());
            if exit_code == 0 {
                ctx.exit_status = 0;
                let run_id = ctx.audit.next_run_id();
                log_process_result(ctx, run_id, started_at, &result)?;
                return Ok(CommandOutcome::Continue(process_result_output(
                    ctx.output_mode,
                    &result,
                )));
            }
            if attempt < attempts {
                let multiplier = if backoff == "exp" {
                    1_u32 << (u32::try_from(attempt - 1).unwrap_or(0))
                } else {
                    u32::try_from(attempt).unwrap_or(1)
                };
                thread::sleep(delay * multiplier);
            }
        }

        let last = history.last().expect("retry must have at least one result");
        ctx.exit_status = last.exit_code;
        let run_id = ctx.audit.next_run_id();
        log_process_result(ctx, run_id, started_at, last)?;
        Ok(CommandOutcome::Continue(process_result_output(
            ctx.output_mode,
            last,
        )))
    }
}

fn split_stage_commands(tokens: &[String]) -> Result<Vec<Vec<String>>, String> {
    let mut stages = Vec::new();
    let mut current = Vec::new();
    for token in tokens {
        if token == "--" {
            if current.is_empty() {
                return Err("empty command found around '--'".to_string());
            }
            stages.push(std::mem::take(&mut current));
            continue;
        }
        current.push(token.clone());
    }
    if current.is_empty() {
        return Err("trailing '--' without a command".to_string());
    }
    stages.push(current);
    Ok(stages)
}

fn render_parallel_output(mode: crate::output::OutputMode, results: &[ProcessResult]) -> Output {
    if mode == crate::output::OutputMode::Text {
        let lines = results
            .iter()
            .enumerate()
            .map(|(index, result)| {
                format!(
                    "[{}/{}] {} {} ({}ms, exit {})",
                    index + 1,
                    results.len(),
                    result.program,
                    result.args.join(" "),
                    result.duration_ms,
                    result.exit_code
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        return Output::text(format!("{lines}\n"));
    }

    let mut root = OutputRecord::new();
    root.insert(
        "results".to_string(),
        OutputValue::Array(
            results
                .iter()
                .enumerate()
                .map(|(index, result)| {
                    let mut row = OutputRecord::new();
                    row.insert(
                        "index".to_string(),
                        OutputValue::Integer(i64::try_from(index).unwrap_or(i64::MAX)),
                    );
                    row.insert(
                        "program".to_string(),
                        OutputValue::from(result.program.clone()),
                    );
                    row.insert(
                        "args".to_string(),
                        OutputValue::Array(
                            result.args.iter().cloned().map(OutputValue::from).collect(),
                        ),
                    );
                    row.insert(
                        "exit_code".to_string(),
                        OutputValue::Integer(i64::from(result.exit_code)),
                    );
                    row.insert(
                        "duration_ms".to_string(),
                        OutputValue::Integer(i64::try_from(result.duration_ms).unwrap_or(i64::MAX)),
                    );
                    OutputValue::from(row)
                })
                .collect(),
        ),
    );
    root.insert(
        "succeeded".to_string(),
        OutputValue::Integer(
            i64::try_from(
                results
                    .iter()
                    .filter(|result| result.exit_code == 0)
                    .count(),
            )
            .unwrap_or(i64::MAX),
        ),
    );
    root.insert(
        "failed".to_string(),
        OutputValue::Integer(
            i64::try_from(
                results
                    .iter()
                    .filter(|result| result.exit_code != 0)
                    .count(),
            )
            .unwrap_or(i64::MAX),
        ),
    );
    Output::Value(OutputValue::from(root))
}

#[cfg(test)]
mod tests {
    use crate::{
        audit::AuditLogger,
        builtins::test_support::{TestDirs, canonical},
        builtins::{BuiltinOutcome, execute_with_stdin},
        command::CommandOutcome,
        diagnostics::DiagnosticsStore,
        edit_state::EditState,
        history::HistoryStore,
        job_manager::JobManager,
        output::{Output, OutputMode},
        parser::ParsedCommand,
    };
    use std::{collections::HashMap, fs, path::PathBuf};

    struct Harness {
        dirs: TestDirs,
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
                dirs,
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
    fn echo_stage(text: &str) -> Vec<String> {
        vec!["cmd".to_string(), "/C".to_string(), format!("echo {text}")]
    }

    #[cfg(not(windows))]
    fn echo_stage(text: &str) -> Vec<String> {
        vec![
            "sh".to_string(),
            "-lc".to_string(),
            format!("printf '{text}\\n'"),
        ]
    }

    #[cfg(windows)]
    fn grep_stage(pattern: &str) -> Vec<String> {
        vec!["findstr".to_string(), pattern.to_string()]
    }

    #[cfg(not(windows))]
    fn grep_stage(pattern: &str) -> Vec<String> {
        vec!["grep".to_string(), pattern.to_string()]
    }

    #[test]
    fn capture_pipe_parallel_and_retry_work() {
        #[cfg(windows)]
        let mut harness = Harness::new(&["cmd", "findstr"]);
        #[cfg(not(windows))]
        let mut harness = Harness::new(&["sh", "grep"]);

        let capture = harness
            .execute(
                ParsedCommand {
                    program: "capture".to_string(),
                    args: echo_stage("capture"),
                },
                OutputMode::Text,
            )
            .expect("capture should succeed");
        match capture {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => assert!(text.to_ascii_lowercase().contains("capture")),
            _ => panic!("capture should return text"),
        }

        let pipe_args = {
            let mut args = echo_stage("HELLO");
            args.push("--".to_string());
            args.extend(grep_stage("HELLO"));
            args
        };
        let pipe = harness
            .execute(
                ParsedCommand {
                    program: "pipe".to_string(),
                    args: pipe_args,
                },
                OutputMode::Text,
            )
            .expect("pipe should succeed");
        match pipe {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => assert!(text.contains("HELLO")),
            _ => panic!("pipe should return text"),
        }

        let parallel_args = {
            let mut args = echo_stage("one");
            args.push("--".to_string());
            args.extend(echo_stage("two"));
            args
        };
        let parallel = harness
            .execute(
                ParsedCommand {
                    program: "parallel".to_string(),
                    args: parallel_args,
                },
                OutputMode::Json,
            )
            .expect("parallel should succeed");
        match parallel {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(value)),
                ..
            } => {
                let rendered = Output::Value(value)
                    .render(OutputMode::Json)
                    .expect("json render should succeed")
                    .expect("json output should exist");
                assert!(rendered.contains("\"succeeded\": 2"));
            }
            _ => panic!("parallel should return structured output"),
        }

        #[cfg(windows)]
        let retry_program = "cmd".to_string();
        #[cfg(windows)]
        let retry_args = vec![
            "/C".to_string(),
            format!(
                "if exist {} (echo ok) else (type nul > {} & exit /b 1)",
                harness.dirs.root.join("flag.txt").display(),
                harness.dirs.root.join("flag.txt").display()
            ),
        ];
        #[cfg(not(windows))]
        let retry_program = "sh".to_string();
        #[cfg(not(windows))]
        let retry_args = vec![
            "-lc".to_string(),
            format!(
                "if [ -f \"{}\" ]; then printf ok\\n; else touch \"{}\"; exit 1; fi",
                harness.dirs.root.join("flag.txt").display(),
                harness.dirs.root.join("flag.txt").display()
            ),
        ];

        let retry = harness
            .execute(
                ParsedCommand {
                    program: "retry".to_string(),
                    args: std::iter::once(retry_program)
                        .chain(retry_args)
                        .chain(["--attempts".to_string(), "2".to_string()])
                        .collect(),
                },
                OutputMode::Text,
            )
            .expect("retry should succeed on the second attempt");
        match retry {
            BuiltinOutcome::Executed { exit_status, .. } => assert_eq!(exit_status, 0),
            _ => panic!("retry should be handled"),
        }
    }
}
