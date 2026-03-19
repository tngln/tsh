use crate::{
    builtins::fs::read_text_input,
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    output::{Output, OutputRecord, OutputValue},
    typed_args::ArgType,
};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(WcCommand))?;
    Ok(())
}

struct WcCommand;

impl Command for WcCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("wc", "count lines, words, and bytes")
            .with_positionals(vec![PositionalArg::remaining(
                "paths",
                ArgType::Path,
                "input files; omit to read from stdin",
            )])
            .with_flags(vec![
                FlagArg::switch("lines", Some('l'), "show line counts only"),
                FlagArg::switch("words", Some('w'), "show word counts only"),
                FlagArg::switch("bytes", Some('c'), "show byte counts only"),
            ])
            .with_examples(vec!["wc src/main.rs", "wc -l Cargo.toml"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let select_lines = ctx.args.flag_enabled("lines");
        let select_words = ctx.args.flag_enabled("words");
        let select_bytes = ctx.args.flag_enabled("bytes");
        let show_all = !select_lines && !select_words && !select_bytes;

        let mut records = Vec::new();
        if let Some(paths) = ctx.args.strings("paths") {
            for target in paths {
                let path = ctx
                    .policy
                    .resolve_existing_path(ctx.cwd.as_path(), Some(target))?;
                let display_path = ctx.display_path(&path);
                let content = crate::text_io::read_text_file(&path, &display_path)?;
                records.push(count_record(Some(display_path), &content));
            }
        } else {
            let (_, content) = read_text_input(ctx, "paths")?;
            records.push(count_record(None, &content));
        }

        if matches!(ctx.output_mode, crate::output::OutputMode::Text) {
            return Ok(CommandOutcome::Continue(Output::text(render_text_counts(
                &records,
                show_all,
                select_lines,
                select_words,
                select_bytes,
            ))));
        }

        if records.len() > 1 {
            let total = sum_records(&records);
            records.push(total);
        }

        Ok(CommandOutcome::Continue(Output::Table(records)))
    }
}

fn count_record(path: Option<String>, content: &str) -> OutputRecord {
    let mut record = OutputRecord::new();
    record.insert(
        "path".to_string(),
        path.map(OutputValue::from)
            .unwrap_or(OutputValue::from("stdin")),
    );
    record.insert(
        "lines".to_string(),
        OutputValue::Integer(
            i64::try_from(
                content
                    .as_bytes()
                    .iter()
                    .filter(|byte| **byte == b'\n')
                    .count(),
            )
            .unwrap_or(i64::MAX),
        ),
    );
    record.insert(
        "words".to_string(),
        OutputValue::Integer(i64::try_from(content.split_whitespace().count()).unwrap_or(i64::MAX)),
    );
    record.insert(
        "bytes".to_string(),
        OutputValue::Integer(i64::try_from(content.len()).unwrap_or(i64::MAX)),
    );
    record
}

fn sum_records(records: &[OutputRecord]) -> OutputRecord {
    let mut total = OutputRecord::new();
    total.insert("path".to_string(), OutputValue::from("total"));
    for key in ["lines", "words", "bytes"] {
        let sum = records
            .iter()
            .filter_map(|record| match record.get(key) {
                Some(OutputValue::Integer(value)) => Some(*value),
                _ => None,
            })
            .sum();
        total.insert(key.to_string(), OutputValue::Integer(sum));
    }
    total
}

fn render_text_counts(
    records: &[OutputRecord],
    show_all: bool,
    show_lines: bool,
    show_words: bool,
    show_bytes: bool,
) -> String {
    let mut lines = Vec::new();
    for record in records {
        let path = match record.get("path") {
            Some(OutputValue::String(value)) => value.as_str(),
            _ => "",
        };
        let counts = [
            ("lines", show_all || show_lines),
            ("words", show_all || show_words),
            ("bytes", show_all || show_bytes),
        ]
        .into_iter()
        .filter(|(_, enabled)| *enabled)
        .filter_map(|(key, _)| match record.get(key) {
            Some(OutputValue::Integer(value)) => Some(format!("{value:>6}")),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ");
        lines.push(format!("{counts}  {path}"));
    }

    if records.len() > 1 {
        let total = sum_records(records);
        let total_text = render_text_counts(&[total], show_all, show_lines, show_words, show_bytes);
        lines.push(total_text.trim_end().to_string());
    }

    lines.join("\n")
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
    fn wc_counts_a_file_in_text_mode() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("sample.txt"), "a b\nc\n").expect("fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let outcome = execute_once(
            &ParsedCommand {
                program: "wc".to_string(),
                args: vec!["sample.txt".to_string()],
            },
            &mut cwd,
            &policy,
            OutputMode::Text,
        )
        .expect("wc should succeed");

        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => {
                assert!(text.contains("/sample.txt"));
                assert!(text.contains("2"));
                assert!(text.contains("3"));
            }
            _ => panic!("wc should return text output"),
        }
    }

    #[test]
    fn wc_counts_stdin_in_json_mode() {
        let dirs = TestDirs::new();
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let mut edit_state = EditState::new();
        let outcome = execute_with_input(
            &ParsedCommand {
                program: "wc".to_string(),
                args: vec!["-l".to_string(), "--json".to_string()],
            },
            &mut cwd,
            &policy,
            OutputMode::Text,
            &mut edit_state,
            Some("a\nb\n"),
        )
        .expect("wc stdin should succeed");

        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Table(rows)),
                output_mode,
                ..
            } => {
                assert_eq!(output_mode, OutputMode::Json);
                let rendered = Output::Table(rows)
                    .render(OutputMode::Json)
                    .expect("json render should succeed")
                    .expect("json output should exist");
                assert!(rendered.contains("\"path\": \"stdin\""));
                assert!(rendered.contains("\"lines\": 2"));
            }
            _ => panic!("wc should return table output"),
        }
    }
}
