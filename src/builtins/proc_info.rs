use crate::{
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
    },
    output::{Output, OutputRecord, OutputValue},
    typed_args::ArgType,
};

pub(crate) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(ProcPolicyCommand))?;
    registry.register(Box::new(PsLogCommand))?;
    Ok(())
}

struct ProcPolicyCommand;
struct PsLogCommand;

impl Command for ProcPolicyCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("proc-policy", "show the active external process policy")
            .with_examples(vec!["proc-policy", "proc-policy --json"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        if ctx.output_mode == crate::output::OutputMode::Text {
            let mut lines = vec!["External Process Policy:".to_string(), String::new()];
            lines.push("Allowed programs:".to_string());
            for program in ctx.policy.allowed_external_commands() {
                let suffix = ctx
                    .policy
                    .external_programs()
                    .get(program)
                    .map(|config| {
                        if config.allow.is_empty() {
                            "[*]".to_string()
                        } else {
                            format!("[{}]", config.allow.join(", "))
                        }
                    })
                    .unwrap_or_else(|| "[*]".to_string());
                lines.push(format!("  {program} {suffix}"));
            }
            lines.push(String::new());
            lines.push(format!(
                "run_timeout: {}s",
                ctx.policy.limits().run_timeout.as_secs()
            ));
            lines.push(format!(
                "spawn_timeout: {}s",
                ctx.policy.limits().spawn_timeout.as_secs()
            ));
            lines.push(format!(
                "max_output_size: {}",
                ctx.policy.limits().max_output_size
            ));
            lines.push(format!(
                "max_concurrent: {}",
                ctx.policy.limits().max_concurrent
            ));
            lines.push(format!(
                "max_pipeline_depth: {}",
                ctx.policy.limits().max_pipeline_depth
            ));
            if let Some(path) = ctx.policy.source_path() {
                lines.push(format!("policy_file: {}", ctx.display_path(path)));
            }
            return Ok(CommandOutcome::Continue(Output::text(format!(
                "{}\n",
                lines.join("\n")
            ))));
        }

        let mut allowed = OutputRecord::new();
        for program in ctx.policy.allowed_external_commands() {
            let mut row = OutputRecord::new();
            if let Some(config) = ctx.policy.external_programs().get(program) {
                row.insert(
                    "subcommands".to_string(),
                    OutputValue::Array(
                        config
                            .allow
                            .iter()
                            .cloned()
                            .map(OutputValue::from)
                            .collect(),
                    ),
                );
                row.insert(
                    "deny".to_string(),
                    OutputValue::Array(
                        config.deny.iter().cloned().map(OutputValue::from).collect(),
                    ),
                );
            }
            allowed.insert(program.clone(), OutputValue::from(row));
        }

        let mut limits = OutputRecord::new();
        limits.insert(
            "run_timeout".to_string(),
            OutputValue::from(format!("{}s", ctx.policy.limits().run_timeout.as_secs())),
        );
        limits.insert(
            "spawn_timeout".to_string(),
            OutputValue::from(format!("{}s", ctx.policy.limits().spawn_timeout.as_secs())),
        );
        limits.insert(
            "max_output_size".to_string(),
            OutputValue::Integer(
                i64::try_from(ctx.policy.limits().max_output_size).unwrap_or(i64::MAX),
            ),
        );
        limits.insert(
            "max_concurrent".to_string(),
            OutputValue::Integer(
                i64::try_from(ctx.policy.limits().max_concurrent).unwrap_or(i64::MAX),
            ),
        );
        limits.insert(
            "max_pipeline_depth".to_string(),
            OutputValue::Integer(
                i64::try_from(ctx.policy.limits().max_pipeline_depth).unwrap_or(i64::MAX),
            ),
        );

        let mut root = OutputRecord::new();
        root.insert("allowed".to_string(), OutputValue::from(allowed));
        root.insert("limits".to_string(), OutputValue::from(limits));
        root.insert(
            "policy_file".to_string(),
            ctx.policy
                .source_path()
                .map(|path| OutputValue::from(ctx.display_path(path)))
                .unwrap_or(OutputValue::Null),
        );
        Ok(CommandOutcome::Continue(Output::Value(OutputValue::from(
            root,
        ))))
    }
}

impl Command for PsLogCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new(
            "ps-log",
            "show process execution entries from the audit log",
        )
        .with_flags(vec![
            FlagArg::value("count", Some('n'), ArgType::Int, "maximum entries to show"),
            FlagArg::value(
                "status",
                None,
                ArgType::Enum(&["ok", "fail", "timeout", "killed"]),
                "filter by process status",
            ),
        ])
        .with_examples(vec!["ps-log", "ps-log --status fail"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let limit = ctx.args.int("count").unwrap_or(50);
        if limit < 0 {
            return Err("count must be zero or greater".to_string());
        }
        let status_filter = ctx.args.string("status");
        let mut entries = ctx
            .audit
            .entries()
            .iter()
            .filter(|entry| entry.event == "process")
            .filter(|entry| {
                status_filter.is_none_or(|status| entry.status.as_deref() == Some(status))
            })
            .cloned()
            .collect::<Vec<_>>();
        if entries.len() > limit as usize {
            entries = entries.split_off(entries.len() - limit as usize);
        }

        if ctx.output_mode == crate::output::OutputMode::Text {
            let text = entries
                .iter()
                .map(|entry| {
                    format!(
                        "{}  {} {}  {}  {}ms",
                        entry.ts,
                        entry.program.clone().unwrap_or_default(),
                        entry.args.join(" "),
                        entry.status.clone().unwrap_or_default(),
                        entry.duration_ms.unwrap_or_default()
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            return Ok(CommandOutcome::Continue(Output::text(format!("{text}\n"))));
        }

        let rows = entries
            .into_iter()
            .map(|entry| {
                let mut row = OutputRecord::new();
                row.insert("timestamp".to_string(), OutputValue::from(entry.ts));
                row.insert(
                    "program".to_string(),
                    entry
                        .program
                        .map(OutputValue::from)
                        .unwrap_or(OutputValue::Null),
                );
                row.insert(
                    "args".to_string(),
                    OutputValue::Array(entry.args.into_iter().map(OutputValue::from).collect()),
                );
                row.insert(
                    "status".to_string(),
                    entry
                        .status
                        .map(OutputValue::from)
                        .unwrap_or(OutputValue::Null),
                );
                row.insert(
                    "exit_code".to_string(),
                    entry
                        .exit_code
                        .map(|value| OutputValue::Integer(i64::from(value)))
                        .unwrap_or(OutputValue::Null),
                );
                row.insert(
                    "duration_ms".to_string(),
                    entry
                        .duration_ms
                        .map(|value| OutputValue::Integer(i64::try_from(value).unwrap_or(i64::MAX)))
                        .unwrap_or(OutputValue::Null),
                );
                row
            })
            .collect::<Vec<_>>();
        Ok(CommandOutcome::Continue(Output::Table(rows)))
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        audit::{AuditEntry, AuditLogger, format_timestamp},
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
    use std::{collections::HashMap, fs, path::PathBuf, time::SystemTime};

    struct Harness {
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
        fn new() -> Self {
            let dirs = TestDirs::new();
            fs::write(
                dirs.root.join(".tsh-policy.toml"),
                "[external]\nallow = [\"cmd\"]\n[limits]\nmax_concurrent = 4\n",
            )
            .expect("policy file should be written");
            let cwd = canonical(&dirs.root);
            let policy = crate::capability::CapabilityPolicy::load(cwd.clone()).expect("policy");
            let audit = AuditLogger::new(policy.workspace_root());
            Self {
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

    #[test]
    fn proc_policy_and_ps_log_render_expected_data() {
        let mut harness = Harness::new();
        harness
            .audit
            .log_process(AuditEntry {
                ts: format_timestamp(SystemTime::now()).expect("timestamp"),
                event: "process".to_string(),
                command: None,
                args: vec!["/C".to_string(), "echo hi".to_string()],
                exit_code: Some(0),
                duration_ms: Some(5),
                program: Some("cmd".to_string()),
                status: Some("ok".to_string()),
                run_id: Some("run-000001".to_string()),
            })
            .expect("audit entry should be written");

        let policy = harness
            .execute(
                ParsedCommand {
                    program: "proc-policy".to_string(),
                    args: vec!["--json".to_string()],
                },
                OutputMode::Text,
            )
            .expect("proc-policy should succeed");
        match policy {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(value)),
                ..
            } => {
                let rendered = Output::Value(value)
                    .render(OutputMode::Json)
                    .expect("json render should succeed")
                    .expect("json output should exist");
                assert!(rendered.contains("\"cmd\""));
                assert!(rendered.contains("\"max_concurrent\": 4"));
            }
            _ => panic!("proc-policy should return structured output"),
        }

        let ps_log = harness
            .execute(
                ParsedCommand {
                    program: "ps-log".to_string(),
                    args: vec!["--status".to_string(), "ok".to_string()],
                },
                OutputMode::Text,
            )
            .expect("ps-log should succeed");
        match ps_log {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => assert!(text.contains("cmd")),
            _ => panic!("ps-log should return text output"),
        }
    }
}
