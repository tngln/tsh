use crate::{
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    output::{Output, OutputRecord, OutputValue},
    typed_args::ArgType,
};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(EnvCommand))?;
    Ok(())
}

struct EnvCommand;

impl Command for EnvCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("env", "show and update session environment variables")
            .with_positionals(vec![
                PositionalArg::optional("name", ArgType::String, "variable name"),
                PositionalArg::optional("value", ArgType::String, "variable value"),
            ])
            .with_flags(vec![FlagArg::value(
                "unset",
                Some('u'),
                ArgType::String,
                "remove a variable from the current session",
            )])
            .with_examples(vec![
                "env",
                "env PATH",
                "env TSH_OUTPUT json",
                "env TSH_OUTPUT=json",
                "env -u TSH_OUTPUT",
            ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        if let Some(name) = ctx.args.string("unset") {
            ctx.env_vars.remove(name);
            return Ok(CommandOutcome::Continue(Output::Nothing));
        }

        match (ctx.args.string("name"), ctx.args.string("value")) {
            (None, None) => {
                if ctx.output_mode == crate::output::OutputMode::Text {
                    let mut entries = ctx
                        .env_vars
                        .iter()
                        .map(|(key, value)| format!("{key}={value}"))
                        .collect::<Vec<_>>();
                    entries.sort();
                    return Ok(CommandOutcome::Continue(Output::text(format!(
                        "{}\n",
                        entries.join("\n")
                    ))));
                }

                let mut variables = OutputRecord::new();
                for (key, value) in ctx.env_vars.iter() {
                    variables.insert(key.clone(), OutputValue::from(value.clone()));
                }
                let mut root = OutputRecord::new();
                root.insert("variables".to_string(), OutputValue::from(variables));
                Ok(CommandOutcome::Continue(Output::Value(OutputValue::from(
                    root,
                ))))
            }
            (Some(name), None) => {
                if let Some((key, value)) = name.split_once('=') {
                    ctx.env_vars.insert(key.to_string(), value.to_string());
                    return Ok(CommandOutcome::Continue(Output::Nothing));
                }

                let value = ctx.env_vars.get(name).cloned().unwrap_or_default();
                Ok(CommandOutcome::Continue(Output::text(format!("{value}\n"))))
            }
            (Some(name), Some(value)) => {
                if name.contains('=') {
                    return Err(
                        "env does not allow both NAME=value and a separate value".to_string()
                    );
                }
                ctx.env_vars.insert(name.to_string(), value.to_string());
                Ok(CommandOutcome::Continue(Output::Nothing))
            }
            (None, Some(_)) => Err("env value requires a variable name".to_string()),
        }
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
    use std::{collections::HashMap, path::PathBuf};

    fn execute_env(
        command: ParsedCommand,
        cwd: &mut PathBuf,
        policy: &crate::capability::CapabilityPolicy,
        env_vars: &mut HashMap<String, String>,
    ) -> Result<crate::builtins::BuiltinOutcome, String> {
        crate::builtins::execute_with_stdin(
            &command,
            cwd,
            policy,
            OutputMode::Text,
            &mut EditState::new(),
            env_vars,
            &mut HistoryStore::new(),
            &mut JobManager::new(),
            &mut AuditLogger::new(policy.workspace_root()),
            &mut DiagnosticsStore::new(),
            None,
        )
    }

    #[test]
    fn env_sets_and_reads_session_variables() {
        let dirs = TestDirs::new();
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let mut env_vars = HashMap::new();

        execute_env(
            ParsedCommand {
                program: "env".to_string(),
                args: vec!["FOO".to_string(), "bar".to_string()],
            },
            &mut cwd,
            &policy,
            &mut env_vars,
        )
        .expect("env set should succeed");

        let outcome = execute_env(
            ParsedCommand {
                program: "env".to_string(),
                args: vec!["FOO".to_string()],
            },
            &mut cwd,
            &policy,
            &mut env_vars,
        )
        .expect("env read should succeed");

        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: crate::command::CommandOutcome::Continue(Output::Text(text)),
                ..
            } => assert_eq!(text, "bar\n"),
            _ => panic!("env read should return text"),
        }
    }
}
