use crate::{
    builtins::fs::{format_system_time, parse_non_negative_int},
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    output::{Output, OutputRecord, OutputValue},
    typed_args::ArgType,
};
use std::fs;

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(StatCommand))?;
    Ok(())
}

struct StatCommand;

impl Command for StatCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("stat", "show file metadata")
            .with_positionals(vec![PositionalArg::remaining(
                "paths",
                ArgType::Path,
                "one or more target paths",
            )])
            .with_flags(vec![FlagArg::value(
                "limit",
                None,
                ArgType::Int,
                "maximum number of items to return",
            )])
            .with_examples(vec![
                "stat src/main.rs",
                "stat src/main.rs Cargo.toml --json",
            ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        if ctx.stdin.is_some() {
            return Err("unused stdin: stat does not read stdin".to_string());
        }
        let paths = ctx
            .args
            .strings("paths")
            .ok_or_else(|| "missing required argument 'paths'".to_string())?;
        let limit = ctx
            .args
            .int("limit")
            .map(|value| parse_non_negative_int(value, "limit"))
            .transpose()?;
        let truncated = limit.is_some_and(|value| value < paths.len());

        let mut items = Vec::new();
        for target in paths.into_iter().take(limit.unwrap_or(usize::MAX)) {
            let path = ctx
                .policy
                .resolve_existing_path(ctx.cwd.as_path(), Some(target))?;
            let display_path = ctx.display_path(&path);
            let metadata = fs::metadata(&path)
                .map_err(|error| format!("failed to inspect '{display_path}': {error}"))?;
            let modified = metadata
                .modified()
                .map_err(|error| format!("failed to inspect '{display_path}': {error}"))?;

            let mut item = OutputRecord::new();
            item.insert("path".to_string(), OutputValue::from(display_path.clone()));
            item.insert(
                "type".to_string(),
                OutputValue::from(if metadata.is_dir() { "dir" } else { "file" }),
            );
            item.insert(
                "size".to_string(),
                OutputValue::Integer(i64::try_from(metadata.len()).unwrap_or(i64::MAX)),
            );
            item.insert(
                "modified".to_string(),
                OutputValue::from(format_system_time(modified)?),
            );
            item.insert(
                "readonly".to_string(),
                OutputValue::Bool(metadata.permissions().readonly()),
            );
            items.push(item);
        }

        Ok(CommandOutcome::Continue(render_collection_output(
            ctx.output_mode,
            items,
            truncated,
        )))
    }
}

pub(super) fn render_collection_output(
    mode: crate::output::OutputMode,
    items: Vec<OutputRecord>,
    truncated: bool,
) -> Output {
    if matches!(mode, crate::output::OutputMode::Text) {
        let lines = items
            .iter()
            .map(|item| {
                let path = item_value(item, "path");
                let file_type = item_value(item, "type");
                let size = match item.get("size") {
                    Some(OutputValue::Integer(value)) => value.to_string(),
                    _ => String::new(),
                };
                let modified = item_value(item, "modified");
                let readonly = item_value(item, "readonly");
                format!("{path}  {file_type}  {size}B  {modified}  readonly={readonly}")
            })
            .collect::<Vec<_>>()
            .join("\n");
        return Output::text(lines);
    }

    let mut root = OutputRecord::new();
    root.insert(
        "items".to_string(),
        OutputValue::Array(items.into_iter().map(OutputValue::from).collect()),
    );
    root.insert("truncated".to_string(), OutputValue::Bool(truncated));
    Output::Value(OutputValue::from(root))
}

fn item_value<'a>(item: &'a OutputRecord, key: &str) -> &'a str {
    match item.get(key) {
        Some(OutputValue::String(value)) => value.as_str(),
        Some(OutputValue::Bool(true)) => "true",
        Some(OutputValue::Bool(false)) => "false",
        Some(OutputValue::Integer(_))
        | Some(OutputValue::Null)
        | Some(OutputValue::Array(_))
        | Some(OutputValue::Object(_))
        | None => "",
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
    fn stat_reports_file_metadata() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("sample.txt"), "hello\n").expect("fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let outcome = execute_once(
            &ParsedCommand {
                program: "stat".to_string(),
                args: vec!["sample.txt".to_string(), "--json".to_string()],
            },
            &mut cwd,
            &policy,
            OutputMode::Text,
        )
        .expect("stat should succeed");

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
                assert!(rendered.contains("\"path\": \"/sample.txt\""));
                assert!(rendered.contains("\"truncated\": false"));
            }
            _ => panic!("stat should return structured output"),
        }
    }
}
