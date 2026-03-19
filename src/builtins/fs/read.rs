use crate::{
    builtins::fs::parse_positive_line_number,
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, PositionalArg,
    },
    output::{Output, OutputRecord, OutputValue},
    text_io,
    typed_args::ArgType,
};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(ReadCommand))?;
    Ok(())
}

struct ReadCommand;

impl Command for ReadCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new(
            "read",
            "print numbered file lines, optionally within a range",
        )
        .with_positionals(vec![
            PositionalArg::required("path", ArgType::Path, "target file"),
            PositionalArg::optional("start_line", ArgType::Int, "starting line number"),
            PositionalArg::optional("end_line", ArgType::Int, "ending line number"),
        ])
        .with_examples(vec!["read src/main.rs", "read src/main.rs 1 20"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let target = ctx
            .args
            .string("path")
            .expect("typed arguments guarantee required path");
        let path = ctx
            .policy
            .resolve_existing_path(ctx.cwd.as_path(), Some(target))?;
        let display_path = ctx.display_path(&path);
        let content = text_io::read_text_file(&path, &display_path)?;

        let start = match ctx.args.int("start_line") {
            Some(value) => parse_positive_line_number(value, "start_line")?,
            None => 1,
        };
        let end = ctx
            .args
            .int("end_line")
            .map(|value| parse_positive_line_number(value, "end_line"))
            .transpose()?;

        if let Some(end) = end {
            if end < start {
                return Err("end_line must be greater than or equal to start_line".to_string());
            }
        }

        let mut lines = Vec::new();
        for (index, line) in content.lines().enumerate() {
            let line_number = index + 1;
            if line_number < start {
                continue;
            }
            if let Some(end) = end {
                if line_number > end {
                    break;
                }
            }

            let mut record = OutputRecord::new();
            record.insert(
                "line".to_string(),
                OutputValue::Integer(i64::try_from(line_number).unwrap_or(i64::MAX)),
            );
            record.insert("content".to_string(), OutputValue::from(line));
            lines.push(record);
        }

        Ok(CommandOutcome::Continue(Output::Lines(lines)))
    }
}
