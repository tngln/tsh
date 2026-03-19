use crate::{
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, PositionalArg,
    },
    output::{Output, OutputRecord, OutputValue},
    typed_args::ArgType,
};
use std::fs;

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(MkdirCommand))?;
    Ok(())
}

struct MkdirCommand;

impl Command for MkdirCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("mkdir", "create one or more directories")
            .with_positionals(vec![PositionalArg::remaining(
                "paths",
                ArgType::Path,
                "directories to create",
            )])
            .with_examples(vec!["mkdir src/new tests/e2e", "mkdir docs/api"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let paths = ctx
            .args
            .strings("paths")
            .ok_or_else(|| "missing required argument 'paths'".to_string())?;

        let mut created = Vec::new();
        for raw in paths {
            let path = ctx
                .policy
                .resolve_path_for_write(ctx.cwd.as_path(), Some(raw))?;
            let display_path = ctx.display_path(&path);
            fs::create_dir_all(&path)
                .map_err(|error| format!("failed to create '{display_path}': {error}"))?;
            created.push(display_path);
        }

        match ctx.output_mode {
            crate::output::OutputMode::Text => Ok(CommandOutcome::Continue(Output::text(
                if created.is_empty() {
                    String::new()
                } else {
                    format!(
                        "{}\n",
                        created
                            .iter()
                            .map(|path| format!("created {path}"))
                            .collect::<Vec<_>>()
                            .join("\n")
                    )
                },
            ))),
            crate::output::OutputMode::Json | crate::output::OutputMode::Xml => {
                let mut root = OutputRecord::new();
                root.insert(
                    "created".to_string(),
                    OutputValue::from(
                        created
                            .iter()
                            .map(|path| OutputValue::from(path.as_str()))
                            .collect::<Vec<_>>(),
                    ),
                );
                Ok(CommandOutcome::Continue(Output::Value(OutputValue::from(
                    root,
                ))))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        builtins::test_support::{TestDirs, canonical, execute_once},
        command::CommandOutcome,
        output::{Output, OutputMode},
        parser::ParsedCommand,
    };

    #[test]
    fn mkdir_creates_directories_recursively() {
        let dirs = TestDirs::new();
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "mkdir".to_string(),
            args: vec!["src/nested".to_string(), "tests/e2e".to_string()],
        };

        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("mkdir should succeed");

        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => {
                assert!(text.contains("created /src/nested"));
                assert!(text.contains("created /tests/e2e"));
            }
            _ => panic!("mkdir should return text output"),
        }

        assert!(dirs.root.join("src").join("nested").is_dir());
        assert!(dirs.root.join("tests").join("e2e").is_dir());
    }
}
