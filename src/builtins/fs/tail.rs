use crate::{
    builtins::fs::{parse_non_negative_int, read_text_input, split_text_lines},
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    output::{OutputRecord, OutputValue},
    typed_args::ArgType,
};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(TailCommand))?;
    Ok(())
}

struct TailCommand;

impl Command for TailCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("tail", "show the last lines of a file or stdin")
            .with_positionals(vec![PositionalArg::optional(
                "path",
                ArgType::Path,
                "target file; omit to read from stdin",
            )])
            .with_flags(vec![FlagArg::value(
                "lines",
                Some('n'),
                ArgType::Int,
                "number of lines to show",
            )])
            .with_examples(vec!["tail README.md", "tail -n 5 Cargo.toml"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let line_limit = match ctx.args.int("lines") {
            Some(value) => parse_non_negative_int(value, "lines")?,
            None => 20,
        };
        let (path, content) = read_text_input(ctx, "path")?;
        let lines = split_text_lines(&content);
        let total_lines = lines.len();
        let start = total_lines.saturating_sub(line_limit);

        let mut items = Vec::with_capacity(total_lines.saturating_sub(start));
        for (index, line) in lines.iter().enumerate().skip(start) {
            let mut entry = OutputRecord::new();
            entry.insert(
                "number".to_string(),
                OutputValue::Integer(i64::try_from(index + 1).unwrap_or(i64::MAX)),
            );
            entry.insert("content".to_string(), OutputValue::from(line.clone()));
            items.push(entry);
        }

        Ok(CommandOutcome::Continue(super::head::render_line_slice(
            ctx.output_mode,
            path,
            items,
            total_lines,
        )))
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        builtins::test_support::{TestDirs, canonical, execute_once, execute_with_input},
        command::CommandOutcome,
        edit_state::EditState,
        output::{Output, OutputMode},
        parser::ParsedCommand,
    };
    use std::fs;

    #[test]
    fn tail_reads_the_last_lines_of_a_file() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("sample.txt"), "a\nb\nc\nd\n").expect("fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let outcome = execute_once(
            &ParsedCommand {
                program: "tail".to_string(),
                args: vec!["sample.txt".to_string(), "-n".to_string(), "2".to_string()],
            },
            &mut cwd,
            &policy,
            OutputMode::Text,
        )
        .expect("tail should succeed");

        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => {
                assert!(text.contains("3  c"));
                assert!(text.contains("4  d"));
                assert!(!text.contains("1  a"));
            }
            _ => panic!("tail should return text output"),
        }
    }

    #[test]
    fn tail_reads_from_stdin_when_path_is_omitted() {
        let dirs = TestDirs::new();
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let mut edit_state = EditState::new();
        let outcome = execute_with_input(
            &ParsedCommand {
                program: "tail".to_string(),
                args: vec!["-n".to_string(), "1".to_string()],
            },
            &mut cwd,
            &policy,
            OutputMode::Text,
            &mut edit_state,
            Some("x\ny\n"),
        )
        .expect("tail stdin should succeed");

        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(crate::output::Output::Text(text)),
                ..
            } => assert!(text.contains("2  y")),
            _ => panic!("tail stdin should return text output"),
        }
    }
}
