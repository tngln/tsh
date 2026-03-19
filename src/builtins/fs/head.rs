use crate::{
    builtins::fs::{parse_non_negative_int, read_text_input, split_text_lines},
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    output::{Output, OutputRecord, OutputValue},
    typed_args::ArgType,
};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(HeadCommand))?;
    Ok(())
}

struct HeadCommand;

impl Command for HeadCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("head", "show the first lines of a file or stdin")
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
            .with_examples(vec!["head README.md", "head -n 5 Cargo.toml"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let line_limit = match ctx.args.int("lines") {
            Some(value) => parse_non_negative_int(value, "lines")?,
            None => 20,
        };
        let (path, content) = read_text_input(ctx, "path")?;
        let lines = split_text_lines(&content);
        let total_lines = lines.len();
        let shown = line_limit.min(total_lines);

        let mut items = Vec::with_capacity(shown);
        for (index, line) in lines.iter().take(shown).enumerate() {
            let mut entry = OutputRecord::new();
            entry.insert(
                "number".to_string(),
                OutputValue::Integer(i64::try_from(index + 1).unwrap_or(i64::MAX)),
            );
            entry.insert("content".to_string(), OutputValue::from(line.clone()));
            items.push(entry);
        }

        Ok(CommandOutcome::Continue(render_line_slice(
            ctx.output_mode,
            path,
            items,
            total_lines,
        )))
    }
}

pub(super) fn render_line_slice(
    mode: crate::output::OutputMode,
    path: Option<String>,
    lines: Vec<OutputRecord>,
    total_lines: usize,
) -> Output {
    if matches!(mode, crate::output::OutputMode::Text) {
        let rendered = lines
            .iter()
            .map(|line| {
                let number = match line.get("number") {
                    Some(OutputValue::Integer(value)) => *value,
                    _ => 0,
                };
                let content = match line.get("content") {
                    Some(OutputValue::String(value)) => value.as_str(),
                    _ => "",
                };
                format!("{number:>6}  {content}")
            })
            .collect::<Vec<_>>()
            .join("\n");
        return Output::text(rendered);
    }

    let mut root = OutputRecord::new();
    root.insert(
        "path".to_string(),
        path.map(OutputValue::from).unwrap_or(OutputValue::Null),
    );
    root.insert(
        "lines".to_string(),
        OutputValue::Array(lines.into_iter().map(OutputValue::from).collect()),
    );
    root.insert(
        "total_lines".to_string(),
        OutputValue::Integer(i64::try_from(total_lines).unwrap_or(i64::MAX)),
    );
    root.insert(
        "shown".to_string(),
        OutputValue::Integer(
            i64::try_from(match root.get("lines") {
                Some(OutputValue::Array(items)) => items.len(),
                _ => 0,
            })
            .unwrap_or(i64::MAX),
        ),
    );
    Output::Value(OutputValue::from(root))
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
    fn head_reads_the_first_lines_of_a_file() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("sample.txt"), "a\nb\nc\nd\n").expect("fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let outcome = execute_once(
            &ParsedCommand {
                program: "head".to_string(),
                args: vec!["sample.txt".to_string(), "-n".to_string(), "2".to_string()],
            },
            &mut cwd,
            &policy,
            OutputMode::Text,
        )
        .expect("head should succeed");

        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => {
                assert!(text.contains("1  a"));
                assert!(text.contains("2  b"));
                assert!(!text.contains("3  c"));
            }
            _ => panic!("head should return text output"),
        }
    }

    #[test]
    fn head_reads_from_stdin_when_path_is_omitted() {
        let dirs = TestDirs::new();
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let mut edit_state = EditState::new();
        let outcome = execute_with_input(
            &ParsedCommand {
                program: "head".to_string(),
                args: vec!["-n".to_string(), "1".to_string(), "--json".to_string()],
            },
            &mut cwd,
            &policy,
            OutputMode::Text,
            &mut edit_state,
            Some("x\ny\n"),
        )
        .expect("head stdin should succeed");

        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(value)),
                output_mode,
                ..
            } => {
                assert_eq!(output_mode, OutputMode::Json);
                let rendered = Output::Value(value)
                    .render(OutputMode::Json)
                    .expect("json render should succeed")
                    .expect("json output should exist");
                assert!(rendered.contains("\"path\": null"));
                assert!(rendered.contains("\"shown\": 1"));
            }
            _ => panic!("head stdin should return structured output"),
        }
    }
}
