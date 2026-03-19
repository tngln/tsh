use crate::{
    builtins::fs::count_path,
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    output::{Output, OutputRecord, OutputValue},
    typed_args::ArgType,
};
use std::fs;

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(RmCommand))?;
    Ok(())
}

struct RmCommand;

impl Command for RmCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("rm", "remove a file or directory")
            .with_positionals(vec![PositionalArg::required(
                "path",
                ArgType::Path,
                "path to remove",
            )])
            .with_flags(vec![
                FlagArg::switch("recursive", Some('r'), "remove directories recursively"),
                FlagArg::switch("force", Some('f'), "ignore missing files"),
                FlagArg::switch("dry-run", None, "preview the removal without writing"),
            ])
            .with_examples(vec!["rm src/old.rs", "rm -r src/deprecated --dry-run"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let raw = ctx
            .args
            .string("path")
            .expect("typed arguments guarantee required path");
        let path = ctx
            .policy
            .resolve_path_for_write(ctx.cwd.as_path(), Some(raw))?;
        let display_path = ctx.display_path(&path);

        if !path.exists() {
            if ctx.args.flag_enabled("force") {
                return Ok(CommandOutcome::Continue(Output::Nothing));
            }
            return Err(format!("path '{display_path}' does not exist"));
        }

        let metadata = fs::metadata(&path)
            .map_err(|error| format!("failed to inspect '{display_path}': {error}"))?;
        if metadata.is_dir() && !ctx.args.flag_enabled("recursive") {
            return Err("removing directories requires --recursive".to_string());
        }

        let counts = count_path(&path)?;
        if !ctx.args.flag_enabled("dry-run") {
            if metadata.is_dir() {
                fs::remove_dir_all(&path)
                    .map_err(|error| format!("failed to remove '{display_path}': {error}"))?;
            } else {
                fs::remove_file(&path)
                    .map_err(|error| format!("failed to remove '{display_path}': {error}"))?;
            }
        }

        let text = if ctx.args.flag_enabled("dry-run") {
            format!(
                "[dry-run] would remove {display_path} ({} files, {} directories)",
                counts.files, counts.dirs
            )
        } else if metadata.is_dir() {
            format!(
                "removed {display_path} ({} files, {} directories)",
                counts.files, counts.dirs
            )
        } else {
            format!("removed {display_path}")
        };

        match ctx.output_mode {
            crate::output::OutputMode::Text => {
                Ok(CommandOutcome::Continue(Output::text(format!("{text}\n"))))
            }
            crate::output::OutputMode::Json | crate::output::OutputMode::Xml => {
                let mut root = OutputRecord::new();
                root.insert("path".to_string(), OutputValue::from(display_path));
                root.insert(
                    "files_removed".to_string(),
                    OutputValue::Integer(i64::try_from(counts.files).unwrap_or(i64::MAX)),
                );
                root.insert(
                    "dirs_removed".to_string(),
                    OutputValue::Integer(i64::try_from(counts.dirs).unwrap_or(i64::MAX)),
                );
                root.insert(
                    "dry_run".to_string(),
                    OutputValue::from(ctx.args.flag_enabled("dry-run")),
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
    use std::fs;

    #[test]
    fn rm_removes_files() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("old.txt"), "hello\n").expect("fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "rm".to_string(),
            args: vec!["old.txt".to_string()],
        };

        let outcome =
            execute_once(&command, &mut cwd, &policy, OutputMode::Text).expect("rm should succeed");

        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => assert!(text.contains("removed /old.txt")),
            _ => panic!("rm should return text output"),
        }

        assert!(!dirs.root.join("old.txt").exists());
    }
}
