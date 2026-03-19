use crate::{
    builtins::fs::ensure_parent_directory,
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    output::{Output, OutputRecord, OutputValue},
    typed_args::ArgType,
};
use std::fs;

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(MvCommand))?;
    Ok(())
}

struct MvCommand;

impl Command for MvCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("mv", "move or rename a file or directory")
            .with_positionals(vec![
                PositionalArg::required("src", ArgType::Path, "source path"),
                PositionalArg::required("dst", ArgType::Path, "destination path"),
            ])
            .with_flags(vec![FlagArg::switch(
                "dry-run",
                None,
                "preview the move without writing",
            )])
            .with_examples(vec!["mv src/old.rs src/new.rs"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let src = ctx
            .args
            .string("src")
            .expect("typed arguments guarantee required src");
        let dst = ctx
            .args
            .string("dst")
            .expect("typed arguments guarantee required dst");
        let src_path = ctx
            .policy
            .resolve_existing_path_for_write(ctx.cwd.as_path(), Some(src))?;
        let dst_path = ctx
            .policy
            .resolve_path_for_write(ctx.cwd.as_path(), Some(dst))?;
        let src_display = ctx.display_path(&src_path);
        let dst_display = ctx.display_path(&dst_path);

        if !ctx.args.flag_enabled("dry-run") {
            ensure_parent_directory(&dst_path, &dst_display)?;
            fs::rename(&src_path, &dst_path).map_err(|error| {
                format!("failed to move '{src_display}' -> '{dst_display}': {error}")
            })?;
        }

        let text = if ctx.args.flag_enabled("dry-run") {
            format!("[dry-run] would move {src_display} -> {dst_display}")
        } else {
            format!("moved {src_display} -> {dst_display}")
        };

        match ctx.output_mode {
            crate::output::OutputMode::Text => {
                Ok(CommandOutcome::Continue(Output::text(format!("{text}\n"))))
            }
            crate::output::OutputMode::Json | crate::output::OutputMode::Xml => {
                let mut root = OutputRecord::new();
                root.insert("src".to_string(), OutputValue::from(src_display));
                root.insert("dst".to_string(), OutputValue::from(dst_display));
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
    fn mv_moves_files() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("old.txt"), "hello\n").expect("fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "mv".to_string(),
            args: vec!["old.txt".to_string(), "new.txt".to_string()],
        };

        let outcome =
            execute_once(&command, &mut cwd, &policy, OutputMode::Text).expect("mv should succeed");

        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => assert!(text.contains("moved /old.txt -> /new.txt")),
            _ => panic!("mv should return text output"),
        }

        assert!(!dirs.root.join("old.txt").exists());
        assert_eq!(
            fs::read_to_string(dirs.root.join("new.txt")).expect("moved file should exist"),
            "hello\n"
        );
    }
}
