use crate::{
    builtins::fs::display_path,
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, PositionalArg,
    },
    output::{Output, OutputRecord, OutputValue},
    typed_args::ArgType,
};
use std::fs;

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(LsCommand))?;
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
