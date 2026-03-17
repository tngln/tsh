use crate::{
    capability::display_path,
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, PositionalArg,
    },
    output::{Output, OutputRecord, OutputValue},
    text_io,
    typed_args::ArgType,
};
use std::fs;

pub(crate) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(LsCommand))?;
    registry.register(Box::new(CatCommand))?;
    registry.register(Box::new(ReadCommand))?;
    Ok(())
}

struct LsCommand;

impl Command for LsCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("ls", "list directory contents")
            .with_positionals(vec![PositionalArg::optional(
                "path",
                ArgType::Path,
                "target directory",
            )])
            .with_examples(vec!["ls", "ls src"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let target = ctx.args.string("path");
        let path = ctx
            .policy
            .resolve_existing_path(ctx.cwd.as_path(), target)?;
        let mut entries = fs::read_dir(&path)
            .map_err(|error| format!("failed to list '{}': {error}", display_path(&path)))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("failed to enumerate '{}': {error}", display_path(&path)))?;

        entries.sort_by_key(|entry| entry.file_name().to_string_lossy().to_ascii_lowercase());

        let rows = entries
            .into_iter()
            .map(|entry| {
                let entry_path = entry.path();
                let metadata = entry.metadata().map_err(|error| {
                    format!("failed to inspect '{}': {error}", display_path(&entry_path))
                })?;

                let mut row = OutputRecord::new();
                let mut name = entry.file_name().to_string_lossy().to_string();
                if metadata.is_dir() {
                    name.push('/');
                }

                row.insert("name".to_string(), OutputValue::from(name));
                row.insert(
                    "type".to_string(),
                    OutputValue::from(if metadata.is_dir() { "dir" } else { "file" }),
                );
                row.insert(
                    "size".to_string(),
                    if metadata.is_file() {
                        OutputValue::Integer(i64::try_from(metadata.len()).unwrap_or(i64::MAX))
                    } else {
                        OutputValue::Null
                    },
                );

                Ok(row)
            })
            .collect::<Result<Vec<_>, String>>()?;

        Ok(CommandOutcome::Continue(Output::Table(rows)))
    }
}

struct CatCommand;

impl Command for CatCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("cat", "print a file as UTF-8 text")
            .with_positionals(vec![PositionalArg::required(
                "path",
                ArgType::Path,
                "target file",
            )])
            .with_examples(vec!["cat README.md"])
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

        Ok(CommandOutcome::Continue(Output::text(content)))
    }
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

fn parse_positive_line_number(value: i64, field_name: &str) -> Result<usize, String> {
    if value <= 0 {
        return Err(format!("{field_name} must be a positive integer"));
    }

    usize::try_from(value).map_err(|_| format!("{field_name} is too large"))
}

#[cfg(test)]
mod tests {
    use crate::{
        builtins::test_support::{TestDirs, canonical, execute_once},
        output::OutputMode,
        parser::ParsedCommand,
    };
    use std::fs;

    #[test]
    fn rejects_non_utf8_files_in_cat() {
        let dirs = TestDirs::new();
        let path = dirs.root.join("invalid.txt");
        fs::write(&path, [0x66_u8, 0x6f, 0x80]).expect("invalid fixture should be written");

        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "cat".to_string(),
            args: vec!["invalid.txt".to_string()],
        };

        let error = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect_err("non-utf8 file should be rejected");

        assert!(error.contains("InvalidEncoding"));
        assert!(error.contains("offset: 2"));
        assert!(error.contains("invalid.txt"));
    }
}
