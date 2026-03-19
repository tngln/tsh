use crate::{
    builtins::fs::{FsCount, copy_path},
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    output::{Output, OutputRecord, OutputValue},
    typed_args::ArgType,
};
use std::fs;

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(CpCommand))?;
    Ok(())
}

struct CpCommand;

impl Command for CpCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("cp", "copy a file or directory")
            .with_positionals(vec![
                PositionalArg::required("src", ArgType::Path, "source path"),
                PositionalArg::required("dst", ArgType::Path, "destination path"),
            ])
            .with_flags(vec![
                FlagArg::switch("recursive", Some('r'), "copy directories recursively"),
                FlagArg::switch("dry-run", None, "preview the copy without writing"),
            ])
            .with_examples(vec![
                "cp src/main.rs src/main.rs.bak",
                "cp -r src src_backup",
            ])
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
            .resolve_existing_path(ctx.cwd.as_path(), Some(src))?;
        let dst_path = ctx
            .policy
            .resolve_path_for_write(ctx.cwd.as_path(), Some(dst))?;
        let src_display = ctx.display_path(&src_path);
        let dst_display = ctx.display_path(&dst_path);
        let metadata = fs::metadata(&src_path)
            .map_err(|error| format!("failed to inspect '{src_display}': {error}"))?;

        if metadata.is_dir() && !ctx.args.flag_enabled("recursive") {
            return Err("copying directories requires --recursive".to_string());
        }

        let counts = if ctx.args.flag_enabled("dry-run") {
            if metadata.is_dir() {
                count_source_for_copy(&src_path)?
            } else {
                FsCount { files: 1, dirs: 0 }
            }
        } else {
            copy_path(&src_path, &dst_path, &dst_display)?
        };

        let text = if ctx.args.flag_enabled("dry-run") {
            format!(
                "[dry-run] would copy {src_display} -> {dst_display} ({} file{}, {} director{})",
                counts.files,
                if counts.files == 1 { "" } else { "s" },
                counts.dirs,
                if counts.dirs == 1 { "y" } else { "ies" }
            )
        } else {
            format!("copied {src_display} -> {dst_display}")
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
                    "files_copied".to_string(),
                    OutputValue::Integer(i64::try_from(counts.files).unwrap_or(i64::MAX)),
                );
                root.insert(
                    "dirs_copied".to_string(),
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

fn count_source_for_copy(path: &std::path::Path) -> Result<FsCount, String> {
    crate::builtins::fs::count_path(path)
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
    fn cp_copies_files() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("a.txt"), "hello\n").expect("fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "cp".to_string(),
            args: vec!["a.txt".to_string(), "b.txt".to_string()],
        };

        let outcome =
            execute_once(&command, &mut cwd, &policy, OutputMode::Text).expect("cp should succeed");

        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => assert!(text.contains("copied /a.txt -> /b.txt")),
            _ => panic!("cp should return text output"),
        }

        assert_eq!(
            fs::read_to_string(dirs.root.join("b.txt")).expect("copied file should exist"),
            "hello\n"
        );
    }
}
