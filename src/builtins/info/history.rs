use crate::{
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    output::{Output, OutputRecord, OutputValue},
    typed_args::ArgType,
};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(HistoryCommand))?;
    Ok(())
}

struct HistoryCommand;

impl Command for HistoryCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("history", "show session command history")
            .with_positionals(vec![PositionalArg::optional(
                "count",
                ArgType::Int,
                "show only the most recent N entries",
            )])
            .with_flags(vec![
                FlagArg::value("grep", None, ArgType::String, "filter entries by substring"),
                FlagArg::switch("clear", None, "clear the current session history"),
            ])
            .with_examples(vec![
                "history",
                "history 20",
                "history --grep cargo",
                "history --clear",
            ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        if ctx.args.flag_enabled("clear") {
            ctx.history.clear();
            return Ok(CommandOutcome::Continue(Output::Nothing));
        }

        let grep = ctx.args.string("grep");
        let count = ctx.args.int("count");
        if let Some(value) = count
            && value < 0
        {
            return Err("count must be zero or greater".to_string());
        }

        let mut items = ctx
            .history
            .entries()
            .iter()
            .filter(|entry| {
                grep.is_none_or(|pattern| {
                    entry
                        .command
                        .to_ascii_lowercase()
                        .contains(&pattern.to_ascii_lowercase())
                })
            })
            .cloned()
            .collect::<Vec<_>>();

        if let Some(limit) = count {
            let limit = usize::try_from(limit).map_err(|_| "count is too large".to_string())?;
            if items.len() > limit {
                items = items.split_off(items.len() - limit);
            }
        }

        if ctx.output_mode == crate::output::OutputMode::Text {
            let text = items
                .iter()
                .map(|entry| {
                    format!(
                        "{:<4} {:<30} exit={}   {}ms",
                        entry.id, entry.command, entry.exit_code, entry.duration_ms
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            return Ok(CommandOutcome::Continue(Output::text(format!("{text}\n"))));
        }

        let rows = items
            .into_iter()
            .map(|entry| {
                let mut row = OutputRecord::new();
                row.insert(
                    "id".to_string(),
                    OutputValue::Integer(i64::try_from(entry.id).unwrap_or(i64::MAX)),
                );
                row.insert("command".to_string(), OutputValue::from(entry.command));
                row.insert("timestamp".to_string(), OutputValue::from(entry.timestamp));
                row.insert(
                    "exit_code".to_string(),
                    OutputValue::Integer(i64::from(entry.exit_code)),
                );
                row.insert(
                    "duration_ms".to_string(),
                    OutputValue::Integer(i64::try_from(entry.duration_ms).unwrap_or(i64::MAX)),
                );
                row
            })
            .collect::<Vec<_>>();

        let mut root = OutputRecord::new();
        root.insert(
            "items".to_string(),
            OutputValue::Array(rows.into_iter().map(OutputValue::from).collect()),
        );
        Ok(CommandOutcome::Continue(Output::Value(OutputValue::from(
            root,
        ))))
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        audit::AuditLogger,
        builtins::test_support::{TestDirs, canonical},
        diagnostics::DiagnosticsStore,
        edit_state::EditState,
        history::HistoryStore,
        job_manager::JobManager,
        output::{Output, OutputMode},
        parser::ParsedCommand,
    };
    use std::{collections::HashMap, path::PathBuf, time::SystemTime};

    fn execute_history(
        command: ParsedCommand,
        cwd: &mut PathBuf,
        policy: &crate::capability::CapabilityPolicy,
        history: &mut HistoryStore,
    ) -> Result<crate::builtins::BuiltinOutcome, String> {
        crate::builtins::execute_with_stdin(
            &command,
            cwd,
            policy,
            OutputMode::Text,
            &mut EditState::new(),
            &mut HashMap::new(),
            history,
            &mut JobManager::new(),
            &mut AuditLogger::new(policy.workspace_root()),
            &mut DiagnosticsStore::new(),
            None,
        )
    }

    #[test]
    fn history_filters_and_limits_entries() {
        let dirs = TestDirs::new();
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let mut history = HistoryStore::new();
        history
            .record(
                "echo one".to_string(),
                SystemTime::now(),
                std::time::Duration::from_millis(2),
                0,
            )
            .expect("first entry should record");
        history
            .record(
                "cargo test".to_string(),
                SystemTime::now(),
                std::time::Duration::from_millis(5),
                101,
            )
            .expect("second entry should record");

        let outcome = execute_history(
            ParsedCommand {
                program: "history".to_string(),
                args: vec!["1".to_string(), "--grep".to_string(), "cargo".to_string()],
            },
            &mut cwd,
            &policy,
            &mut history,
        )
        .expect("history should succeed");

        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: crate::command::CommandOutcome::Continue(Output::Text(text)),
                ..
            } => assert!(text.contains("cargo test")),
            _ => panic!("history should return text output"),
        }
    }
}
