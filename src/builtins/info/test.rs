use crate::{
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    output::{Output, OutputRecord, OutputValue},
    typed_args::ArgType,
};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(TestCommand))?;
    Ok(())
}

struct TestCommand;

impl Command for TestCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("test", "evaluate simple file and string conditions")
            .with_positionals(vec![PositionalArg::remaining(
                "expr",
                ArgType::String,
                "test expression tokens",
            )])
            .with_flags(vec![
                FlagArg::value(
                    "exists",
                    Some('e'),
                    ArgType::Path,
                    "check whether a path exists",
                ),
                FlagArg::value(
                    "file",
                    Some('f'),
                    ArgType::Path,
                    "check whether a path is a file",
                ),
                FlagArg::value(
                    "dir",
                    Some('d'),
                    ArgType::Path,
                    "check whether a path is a directory",
                ),
                FlagArg::value(
                    "non-empty-file",
                    Some('s'),
                    ArgType::Path,
                    "check whether a file is non-empty",
                ),
                FlagArg::value(
                    "empty",
                    Some('z'),
                    ArgType::String,
                    "check whether a string is empty",
                ),
                FlagArg::value(
                    "non-empty",
                    Some('n'),
                    ArgType::String,
                    "check whether a string is non-empty",
                ),
            ])
            .with_examples(vec![
                "test -e Cargo.toml",
                "test -n value && echo ok",
                "test left != right",
            ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        if ctx.stdin.is_some() {
            return Err("unused stdin: test does not read stdin".to_string());
        }

        let expression = render_expression(&ctx.args)?;
        if expression.is_empty() {
            return Err("test requires an expression".to_string());
        }

        let result = evaluate_expression(&expression, ctx)?;
        ctx.exit_status = if result { 0 } else { 1 };

        if ctx.output_mode == crate::output::OutputMode::Text {
            return Ok(CommandOutcome::Continue(Output::Nothing));
        }

        let mut root = OutputRecord::new();
        root.insert("result".to_string(), OutputValue::Bool(result));
        Ok(CommandOutcome::Continue(Output::Value(OutputValue::from(
            root,
        ))))
    }
}

fn render_expression(args: &crate::typed_args::ParsedArgs) -> Result<Vec<String>, String> {
    for (flag, token) in [
        ("exists", "-e"),
        ("file", "-f"),
        ("dir", "-d"),
        ("non-empty-file", "-s"),
        ("empty", "-z"),
        ("non-empty", "-n"),
    ] {
        if let Some(value) = args.string(flag) {
            return Ok(vec![token.to_string(), value.to_string()]);
        }
    }

    Ok(args
        .strings("expr")
        .unwrap_or_default()
        .into_iter()
        .map(ToOwned::to_owned)
        .collect())
}

fn evaluate_expression(
    expression: &[String],
    ctx: &mut CommandContext<'_>,
) -> Result<bool, String> {
    match expression {
        [flag, value] if flag == "-z" => Ok(value.is_empty()),
        [flag, value] if flag == "-n" => Ok(!value.is_empty()),
        [flag, path] if matches!(flag.as_str(), "-e" | "-f" | "-d" | "-s") => {
            let path = ctx.policy.resolve_path(ctx.cwd.as_path(), Some(path))?;
            let metadata = std::fs::metadata(&path).ok();
            Ok(match flag.as_str() {
                "-e" => metadata.is_some(),
                "-f" => metadata.as_ref().is_some_and(|meta| meta.is_file()),
                "-d" => metadata.as_ref().is_some_and(|meta| meta.is_dir()),
                "-s" => metadata.as_ref().is_some_and(|meta| meta.is_file() && meta.len() > 0),
                _ => false,
            })
        }
        [left, op, right] if op == "=" => Ok(left == right),
        [left, op, right] if op == "!=" => Ok(left != right),
        _ => Err(
            "unsupported test expression; supported forms: -e/-f/-d/-s PATH, -z VALUE, -n VALUE, A = B, A != B"
                .to_string(),
        ),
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
    use std::{collections::HashMap, fs, path::PathBuf};

    fn execute_test(
        command: ParsedCommand,
        cwd: &mut PathBuf,
        policy: &crate::capability::CapabilityPolicy,
    ) -> Result<crate::builtins::BuiltinOutcome, String> {
        crate::builtins::execute_with_stdin(
            &command,
            cwd,
            policy,
            OutputMode::Text,
            &mut EditState::new(),
            &mut HashMap::new(),
            &mut HistoryStore::new(),
            &mut JobManager::new(),
            &mut AuditLogger::new(policy.workspace_root()),
            &mut DiagnosticsStore::new(),
            None,
        )
    }

    #[test]
    fn test_checks_file_predicates_and_json_output() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("file.txt"), "hello\n").expect("fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);

        let exists = execute_test(
            ParsedCommand {
                program: "test".to_string(),
                args: vec![
                    "-e".to_string(),
                    "file.txt".to_string(),
                    "--json".to_string(),
                ],
            },
            &mut cwd,
            &policy,
        )
        .expect("test should succeed");

        match exists {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: crate::command::CommandOutcome::Continue(Output::Value(value)),
                exit_status,
                ..
            } => {
                assert_eq!(exit_status, 0);
                let rendered = Output::Value(value)
                    .render(OutputMode::Json)
                    .expect("json render should succeed")
                    .expect("json output should exist");
                assert!(rendered.contains("\"result\": true"));
            }
            _ => panic!("test should return structured output"),
        }
    }

    #[test]
    fn test_returns_false_without_an_error() {
        let dirs = TestDirs::new();
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);

        let outcome = execute_test(
            ParsedCommand {
                program: "test".to_string(),
                args: vec!["left".to_string(), "!=".to_string(), "left".to_string()],
            },
            &mut cwd,
            &policy,
        )
        .expect("false test should still execute");

        match outcome {
            crate::builtins::BuiltinOutcome::Executed { exit_status, .. } => {
                assert_eq!(exit_status, 1);
            }
            _ => panic!("test should execute as a builtin"),
        }
    }
}
