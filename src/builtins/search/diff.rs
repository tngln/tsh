use super::{build_diff, parse_non_negative_int, render_diff_output, render_diff_stat_output};
use crate::{
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    text_io,
    typed_args::ArgType,
};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(DiffCommand))?;
    Ok(())
}

struct DiffCommand;

impl Command for DiffCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("diff", "compare two files")
            .with_positionals(vec![
                PositionalArg::required("file1", ArgType::Path, "original file"),
                PositionalArg::required("file2", ArgType::Path, "updated file"),
            ])
            .with_flags(vec![
                FlagArg::value("unified", Some('u'), ArgType::Int, "context lines"),
                FlagArg::switch("stat", None, "show only file-level statistics"),
                FlagArg::switch(
                    "line-numbers",
                    None,
                    "show line numbers in structured output",
                ),
            ])
            .with_examples(vec![
                "diff src/a.rs src/b.rs",
                "diff src/a.rs src/b.rs --stat",
                "diff src/a.rs src/b.rs -u 5 --json",
            ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let file1 = ctx
            .args
            .string("file1")
            .expect("typed arguments guarantee required file1");
        let file2 = ctx
            .args
            .string("file2")
            .expect("typed arguments guarantee required file2");
        let old_path = ctx
            .policy
            .resolve_existing_path(ctx.cwd.as_path(), Some(file1))?;
        let new_path = ctx
            .policy
            .resolve_existing_path(ctx.cwd.as_path(), Some(file2))?;
        let old_display = ctx.display_path(&old_path);
        let new_display = ctx.display_path(&new_path);
        let old_content = text_io::read_text_file(&old_path, &old_display)?;
        let new_content = text_io::read_text_file(&new_path, &new_display)?;
        let context = match ctx.args.int("unified") {
            Some(value) => parse_non_negative_int(value, "unified")?,
            None => 3,
        };
        let diff = build_diff(&old_content, &new_content, context);

        if ctx.args.flag_enabled("stat") {
            return Ok(CommandOutcome::Continue(render_diff_stat_output(
                ctx.output_mode,
                &old_display,
                &new_display,
                diff.lines_added,
                diff.lines_removed,
            )));
        }

        Ok(CommandOutcome::Continue(render_diff_output(
            ctx.output_mode,
            &old_display,
            &new_display,
            &diff.hunks,
        )))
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
    fn diff_renders_unified_text_output() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("old.txt"), "a\nb\nc\n").expect("old fixture should be written");
        fs::write(dirs.root.join("new.txt"), "a\nx\nc\n").expect("new fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "diff".to_string(),
            args: vec!["old.txt".to_string(), "new.txt".to_string()],
        };
        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("diff should succeed");
        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => {
                assert!(text.contains("--- a/old.txt"));
                assert!(text.contains("+++ b/new.txt"));
                assert!(text.contains("-b"));
                assert!(text.contains("+x"));
            }
            _ => panic!("diff should return text output"),
        }
    }

    #[test]
    fn diff_supports_stat_and_json_modes() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("old.txt"), "a\nb\nc\n").expect("old fixture should be written");
        fs::write(dirs.root.join("new.txt"), "a\nx\nc\n").expect("new fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let stat_command = ParsedCommand {
            program: "diff".to_string(),
            args: vec![
                "old.txt".to_string(),
                "new.txt".to_string(),
                "--stat".to_string(),
            ],
        };
        let json_command = ParsedCommand {
            program: "diff".to_string(),
            args: vec![
                "old.txt".to_string(),
                "new.txt".to_string(),
                "--json".to_string(),
            ],
        };
        let stat_out = execute_once(&stat_command, &mut cwd, &policy, OutputMode::Text)
            .expect("diff --stat should succeed");
        let json_out = execute_once(&json_command, &mut cwd, &policy, OutputMode::Text)
            .expect("diff --json should succeed");

        match stat_out {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => assert!(text.contains("/old.txt -> /new.txt: 1 insertion, 1 deletion")),
            _ => panic!("diff --stat should return text output"),
        }

        match json_out {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(value)),
                output_mode,
                ..
            } => {
                assert_eq!(output_mode, OutputMode::Json);
                let rendered = Output::Value(value)
                    .render(OutputMode::Json)
                    .expect("diff value should render")
                    .expect("diff value should produce json");
                assert!(rendered.contains("\"hunks\""));
                assert!(rendered.contains("\"type\": \"delete\""));
                assert!(rendered.contains("\"type\": \"insert\""));
            }
            _ => panic!("diff should produce structured json output"),
        }
    }
}
