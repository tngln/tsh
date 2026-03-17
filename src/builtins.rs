use crate::{
    capability::{CapabilityPolicy, display_path},
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        FlagKind, PositionalArg,
    },
    output::{Output, OutputMode, OutputRecord, OutputValue},
    parser::ParsedCommand,
    text_io,
    typed_args::{self, ArgType},
};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub enum BuiltinOutcome {
    Executed {
        outcome: CommandOutcome,
        output_mode: OutputMode,
    },
    Unhandled,
}

pub fn execute(
    command: &ParsedCommand,
    cwd: &mut PathBuf,
    policy: &CapabilityPolicy,
    default_output_mode: OutputMode,
) -> Result<BuiltinOutcome, String> {
    let registry = registry()?;
    let Some(builtin) = registry.get(&command.program) else {
        return Ok(BuiltinOutcome::Unhandled);
    };

    let signature = builtin.signature();
    let (args, output_override) = crate::parser::extract_output_mode(&command.args)?;
    let parsed_args = typed_args::parse(&signature, &args)?;
    let output_mode = output_override.unwrap_or(default_output_mode);
    let mut ctx = CommandContext {
        cwd,
        policy,
        registry: &registry,
        stdin: None,
        output_mode,
        args: parsed_args,
    };
    let _ = (ctx.stdin, ctx.output_mode);

    Ok(BuiltinOutcome::Executed {
        outcome: builtin.run(&mut ctx)?,
        output_mode,
    })
}

fn registry() -> Result<CommandRegistry, String> {
    let mut registry = CommandRegistry::new();
    registry.register(Box::new(PwdCommand))?;
    registry.register(Box::new(CdCommand))?;
    registry.register(Box::new(LsCommand))?;
    registry.register(Box::new(CatCommand))?;
    registry.register(Box::new(ReadCommand))?;
    registry.register(Box::new(WriteCommand))?;
    registry.register(Box::new(InsertCommand))?;
    registry.register(Box::new(ReplaceCommand))?;
    registry.register(Box::new(DeleteCommand))?;
    registry.register(Box::new(EchoCommand))?;
    registry.register(Box::new(WhichCommand))?;
    registry.register(Box::new(InspectCommand))?;
    registry.register(Box::new(HelpCommand))?;
    registry.register(Box::new(ExitCommand))?;
    Ok(registry)
}

struct PwdCommand;

impl Command for PwdCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("pwd", "print the current working directory").with_examples(vec![
            "pwd",
            "pwd --json",
            "pwd --xml",
        ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        Ok(CommandOutcome::Continue(Output::text(format!(
            "{}\n",
            ctx.display_path(ctx.cwd.as_path())
        ))))
    }
}

struct CdCommand;

impl Command for CdCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("cd", "change directory within the workspace root")
            .with_positionals(vec![PositionalArg::required(
                "path",
                ArgType::Path,
                "target directory",
            )])
            .with_examples(vec!["cd src"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let target = ctx
            .args
            .string("path")
            .expect("typed arguments guarantee required path");
        *ctx.cwd = ctx
            .policy
            .resolve_existing_path(ctx.cwd.as_path(), Some(target))?;
        Ok(CommandOutcome::Continue(Output::Nothing))
    }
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

struct EchoCommand;

impl Command for EchoCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("echo", "print arguments back to the terminal")
            .with_positionals(vec![PositionalArg::remaining(
                "args",
                ArgType::String,
                "text to print",
            )])
            .with_examples(vec!["echo hello world"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let rendered = ctx.args.strings("args").unwrap_or_default().join(" ");
        Ok(CommandOutcome::Continue(Output::text(format!(
            "{rendered}\n"
        ))))
    }
}

struct WriteCommand;

impl Command for WriteCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("write", "create or overwrite a file")
            .with_positionals(vec![
                PositionalArg::required("path", ArgType::Path, "target file"),
                PositionalArg::optional("content", ArgType::String, "content to write"),
            ])
            .with_flags(vec![
                FlagArg::switch("append", Some('a'), "append instead of overwriting"),
                FlagArg::switch("stdin", None, "read content from stdin"),
            ])
            .with_examples(vec![
                "write src/helper.rs \"fn help() {}\\n\"",
                "write -a notes.txt \"another line\\n\"",
            ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let content = resolve_edit_content(ctx)?;
        let target = ctx
            .args
            .string("path")
            .expect("typed arguments guarantee required path");
        let path = ctx.policy.resolve_path(ctx.cwd.as_path(), Some(target))?;
        let display_path = ctx.display_path(&path);

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                format!("failed to create parent directory for '{display_path}': {error}")
            })?;
        }

        if ctx.args.flag_enabled("append") {
            let mut existing = if path.exists() {
                text_io::read_text_file(&path, &display_path)?
            } else {
                String::new()
            };
            existing.push_str(&content);
            fs::write(&path, existing.as_bytes())
                .map_err(|error| format!("failed to write '{display_path}': {error}"))?;
        } else {
            fs::write(&path, content.as_bytes())
                .map_err(|error| format!("failed to write '{display_path}': {error}"))?;
        }

        let summary = edit_summary_record(
            &display_path,
            "write",
            &content,
            Some(("bytes", i64::try_from(content.len()).unwrap_or(i64::MAX))),
            None,
            None,
            None,
            None,
        );

        Ok(CommandOutcome::Continue(edit_output(
            ctx.output_mode,
            summary,
            format!("wrote {display_path}"),
        )))
    }
}

struct InsertCommand;

impl Command for InsertCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("insert", "insert content before a line")
            .with_positionals(vec![
                PositionalArg::required("path", ArgType::Path, "target file"),
                PositionalArg::required("line", ArgType::Int, "line number before which to insert"),
                PositionalArg::optional("content", ArgType::String, "content to insert"),
            ])
            .with_flags(vec![FlagArg::switch(
                "stdin",
                None,
                "read content from stdin",
            )])
            .with_examples(vec!["insert src/main.rs 1 \"// header\\n\""])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let content = resolve_edit_content(ctx)?;
        let line = parse_insert_line(
            ctx.args
                .int("line")
                .expect("typed arguments guarantee required line"),
        )?;
        let target = ctx
            .args
            .string("path")
            .expect("typed arguments guarantee required path");
        let path = ctx
            .policy
            .resolve_existing_path(ctx.cwd.as_path(), Some(target))?;
        let display_path = ctx.display_path(&path);
        let original = text_io::read_text_file(&path, &display_path)?;
        let updated = apply_insert(&original, line, &content);
        fs::write(&path, updated.as_bytes())
            .map_err(|error| format!("failed to write '{display_path}': {error}"))?;

        let total_lines = count_lines(&updated);
        let inserted = count_lines(&content);
        let summary = edit_summary_record(
            &display_path,
            "insert",
            &content,
            None,
            Some(("line", i64::try_from(line).unwrap_or(i64::MAX))),
            Some((
                "lines_inserted",
                i64::try_from(inserted).unwrap_or(i64::MAX),
            )),
            Some((
                "total_lines",
                i64::try_from(total_lines).unwrap_or(i64::MAX),
            )),
            None,
        );

        Ok(CommandOutcome::Continue(edit_output(
            ctx.output_mode,
            summary,
            format!(
                "inserted into {display_path} at line {line} ({inserted} lines inserted, {total_lines} total)"
            ),
        )))
    }
}

struct ReplaceCommand;

impl Command for ReplaceCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("replace", "replace a range of lines")
            .with_positionals(vec![
                PositionalArg::required("path", ArgType::Path, "target file"),
                PositionalArg::required("start", ArgType::Int, "starting line number"),
                PositionalArg::required("end", ArgType::Int, "ending line number"),
                PositionalArg::optional("content", ArgType::String, "replacement content"),
            ])
            .with_flags(vec![
                FlagArg::switch("dry-run", None, "preview the edit without writing"),
                FlagArg::switch("stdin", None, "read content from stdin"),
            ])
            .with_examples(vec!["replace src/main.rs 10 12 \"fn main() {}\\n\""])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let content = resolve_edit_content(ctx)?;
        let start = parse_positive_line_number(
            ctx.args
                .int("start")
                .expect("typed arguments guarantee required start"),
            "start",
        )?;
        let end = parse_positive_line_number(
            ctx.args
                .int("end")
                .expect("typed arguments guarantee required end"),
            "end",
        )?;
        if end < start {
            return Err("end must be greater than or equal to start".to_string());
        }

        let target = ctx
            .args
            .string("path")
            .expect("typed arguments guarantee required path");
        let path = ctx
            .policy
            .resolve_existing_path(ctx.cwd.as_path(), Some(target))?;
        let display_path = ctx.display_path(&path);
        let original = text_io::read_text_file(&path, &display_path)?;
        let original_line_count = count_lines(&original);
        ensure_line_range(start, end, original_line_count, &display_path)?;
        let updated = apply_replace(&original, start, end, &content);

        if !ctx.args.flag_enabled("dry-run") {
            fs::write(&path, updated.as_bytes())
                .map_err(|error| format!("failed to write '{display_path}': {error}"))?;
        }

        let summary = edit_summary_record(
            &display_path,
            if ctx.args.flag_enabled("dry-run") {
                "replace-dry-run"
            } else {
                "replace"
            },
            &content,
            None,
            Some(("start", i64::try_from(start).unwrap_or(i64::MAX))),
            Some(("end", i64::try_from(end).unwrap_or(i64::MAX))),
            Some((
                "lines_removed",
                i64::try_from(end - start + 1).unwrap_or(i64::MAX),
            )),
            Some((
                "total_lines",
                i64::try_from(count_lines(&updated)).unwrap_or(i64::MAX),
            )),
        );

        let text = if ctx.args.flag_enabled("dry-run") {
            format!("[dry-run] would replace {display_path} lines {start}-{end}")
        } else {
            format!("replaced {display_path} lines {start}-{end}")
        };

        Ok(CommandOutcome::Continue(edit_output(
            ctx.output_mode,
            summary,
            text,
        )))
    }
}

struct DeleteCommand;

impl Command for DeleteCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("delete", "delete a range of lines")
            .with_positionals(vec![
                PositionalArg::required("path", ArgType::Path, "target file"),
                PositionalArg::required("start", ArgType::Int, "starting line number"),
                PositionalArg::required("end", ArgType::Int, "ending line number"),
            ])
            .with_flags(vec![FlagArg::switch(
                "dry-run",
                None,
                "preview the edit without writing",
            )])
            .with_examples(vec![
                "delete src/main.rs 10 12",
                "delete src/main.rs 1 1 --dry-run",
            ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let start = parse_positive_line_number(
            ctx.args
                .int("start")
                .expect("typed arguments guarantee required start"),
            "start",
        )?;
        let end = parse_positive_line_number(
            ctx.args
                .int("end")
                .expect("typed arguments guarantee required end"),
            "end",
        )?;
        if end < start {
            return Err("end must be greater than or equal to start".to_string());
        }

        let target = ctx
            .args
            .string("path")
            .expect("typed arguments guarantee required path");
        let path = ctx
            .policy
            .resolve_existing_path(ctx.cwd.as_path(), Some(target))?;
        let display_path = ctx.display_path(&path);
        let original = text_io::read_text_file(&path, &display_path)?;
        let original_line_count = count_lines(&original);
        ensure_line_range(start, end, original_line_count, &display_path)?;
        let updated = apply_replace(&original, start, end, "");

        if !ctx.args.flag_enabled("dry-run") {
            fs::write(&path, updated.as_bytes())
                .map_err(|error| format!("failed to write '{display_path}': {error}"))?;
        }

        let summary = edit_summary_record(
            &display_path,
            if ctx.args.flag_enabled("dry-run") {
                "delete-dry-run"
            } else {
                "delete"
            },
            "",
            None,
            Some(("start", i64::try_from(start).unwrap_or(i64::MAX))),
            Some(("end", i64::try_from(end).unwrap_or(i64::MAX))),
            Some((
                "lines_removed",
                i64::try_from(end - start + 1).unwrap_or(i64::MAX),
            )),
            Some((
                "total_lines",
                i64::try_from(count_lines(&updated)).unwrap_or(i64::MAX),
            )),
        );

        let text = if ctx.args.flag_enabled("dry-run") {
            format!("[dry-run] would delete {display_path} lines {start}-{end}")
        } else {
            format!("deleted {display_path} lines {start}-{end}")
        };

        Ok(CommandOutcome::Continue(edit_output(
            ctx.output_mode,
            summary,
            text,
        )))
    }
}

struct WhichCommand;

impl Command for WhichCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new(
            "which",
            "show whether a command is builtin, allowed, or blocked",
        )
        .with_positionals(vec![PositionalArg::required(
            "command",
            ArgType::String,
            "command name",
        )])
        .with_examples(vec!["which pwd", "which cargo"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let command = ctx
            .args
            .string("command")
            .expect("typed arguments guarantee required command name");

        Ok(CommandOutcome::Continue(Output::text(format!(
            "{}\n",
            which_output(command, ctx.registry, ctx.policy)
        ))))
    }
}

struct InspectCommand;

impl Command for InspectCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("inspect", "print workspace and capability information")
            .with_examples(vec!["inspect"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let mut lines = vec![
            format!(
                "workspace_root = {}",
                display_path(ctx.policy.workspace_root())
            ),
            format!("cwd            = {}", ctx.display_path(ctx.cwd.as_path())),
        ];

        if ctx.policy.allowed_external_commands().is_empty() {
            lines.push("external       = disabled".to_string());
        } else {
            let commands = ctx
                .policy
                .allowed_external_commands()
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            lines.push(format!("external       = {commands}"));
        }

        Ok(CommandOutcome::Continue(Output::text(format!(
            "{}\n",
            lines.join("\n")
        ))))
    }
}

struct HelpCommand;

impl Command for HelpCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("help", "show builtin command help")
            .with_positionals(vec![PositionalArg::optional(
                "command",
                ArgType::String,
                "builtin command name",
            )])
            .with_flags(vec![FlagArg::switch(
                "list",
                None,
                "list command names only",
            )])
            .with_examples(vec!["help", "help pwd", "help --list", "help --json"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        if ctx.args.flag_enabled("list") {
            let names = ctx
                .registry
                .signatures()
                .into_iter()
                .map(|signature| signature.name.to_string())
                .collect::<Vec<_>>();

            return Ok(CommandOutcome::Continue(Output::text(format!(
                "{}\n",
                names.join("\n")
            ))));
        }

        if let Some(command_name) = ctx.args.string("command") {
            let command = ctx
                .registry
                .get(command_name)
                .ok_or_else(|| format!("unknown builtin '{command_name}'"))?;
            let signature = command.signature();

            if ctx.output_mode != OutputMode::Text {
                let mut root = OutputRecord::new();
                root.insert("command".to_string(), command_schema_value(&signature));
                return Ok(CommandOutcome::Continue(Output::Value(OutputValue::from(
                    root,
                ))));
            }

            return Ok(CommandOutcome::Continue(Output::text(format!(
                "{}\n",
                render_command_help(&signature)
            ))));
        }

        if ctx.output_mode != OutputMode::Text {
            let commands = ctx
                .registry
                .signatures()
                .into_iter()
                .map(|signature| command_schema_value(&signature))
                .collect::<Vec<_>>();

            let mut root = OutputRecord::new();
            root.insert("commands".to_string(), OutputValue::from(commands));

            return Ok(CommandOutcome::Continue(Output::Value(OutputValue::from(
                root,
            ))));
        }

        let mut lines = vec!["tsh builtins:".to_string()];
        for signature in ctx.registry.signatures() {
            lines.push(format!(
                "  {:<22} {}",
                signature.name, signature.description
            ));
        }
        lines.push(String::new());
        lines.push("Use 'help <command>' for detailed usage.".to_string());
        lines.push("External commands are denied by default.".to_string());
        lines.push("Use TSH_ALLOW_EXTERNAL=git,cargo,rustc to allow specific tools.".to_string());

        Ok(CommandOutcome::Continue(Output::text(format!(
            "{}\n",
            lines.join("\n")
        ))))
    }
}

struct ExitCommand;

impl Command for ExitCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("exit", "leave the shell").with_examples(vec!["exit"])
    }

    fn run(&self, _ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        Ok(CommandOutcome::Exit(Output::Nothing))
    }
}

fn parse_positive_line_number(value: i64, field_name: &str) -> Result<usize, String> {
    if value <= 0 {
        return Err(format!("{field_name} must be a positive integer"));
    }

    usize::try_from(value).map_err(|_| format!("{field_name} is too large"))
}

fn parse_insert_line(value: i64) -> Result<usize, String> {
    if value < 0 {
        return Err("line must be zero or a positive integer".to_string());
    }

    usize::try_from(value).map_err(|_| "line is too large".to_string())
}

fn resolve_edit_content(ctx: &CommandContext<'_>) -> Result<String, String> {
    let stdin_requested = ctx.args.flag_enabled("stdin");
    let inline_content = ctx.args.string("content");

    match (stdin_requested, inline_content) {
        (true, Some(_)) => Err("content argument and --stdin are mutually exclusive".to_string()),
        (true, None) => ctx
            .stdin
            .map(str::to_string)
            .ok_or_else(|| "stdin was requested but no stdin content is available".to_string()),
        (false, Some(content)) => Ok(content.to_string()),
        (false, None) => Ok(String::new()),
    }
}

fn split_lines_preserve_trailing(text: &str) -> (Vec<String>, bool) {
    let trailing_newline = text.ends_with('\n');
    let trimmed = if trailing_newline {
        &text[..text.len() - 1]
    } else {
        text
    };

    let lines = if trimmed.is_empty() {
        Vec::new()
    } else {
        trimmed.split('\n').map(|line| line.to_string()).collect()
    };

    (lines, trailing_newline)
}

fn join_lines(lines: &[String], trailing_newline: bool) -> String {
    let mut text = lines.join("\n");
    if trailing_newline {
        text.push('\n');
    }
    text
}

fn apply_insert(original: &str, line: usize, content: &str) -> String {
    let (mut lines, trailing_newline) = split_lines_preserve_trailing(original);
    let (content_lines, _) = split_lines_preserve_trailing(content);
    let insert_at = if line == 0 {
        0
    } else {
        (line - 1).min(lines.len())
    };
    lines.splice(insert_at..insert_at, content_lines);
    join_lines(&lines, trailing_newline || content.ends_with('\n'))
}

fn apply_replace(original: &str, start: usize, end: usize, content: &str) -> String {
    let (mut lines, trailing_newline) = split_lines_preserve_trailing(original);
    let (content_lines, _) = split_lines_preserve_trailing(content);
    lines.splice((start - 1)..end, content_lines);
    join_lines(&lines, trailing_newline || content.ends_with('\n'))
}

fn count_lines(text: &str) -> usize {
    if text.is_empty() {
        0
    } else {
        text.lines().count()
    }
}

fn ensure_line_range(
    start: usize,
    end: usize,
    total_lines: usize,
    display_path: &str,
) -> Result<(), String> {
    if total_lines == 0 {
        return Err(format!(
            "line range out of bounds\n  file: {display_path} (0 lines)\n  range: {start}..{end}\n  hint: file is empty"
        ));
    }

    if start > total_lines || end > total_lines {
        return Err(format!(
            "line range out of bounds\n  file: {display_path} ({total_lines} lines)\n  range: {start}..{end}\n  hint: end must be <= {total_lines}"
        ));
    }

    Ok(())
}

fn edit_summary_record(
    path: &str,
    action: &str,
    content: &str,
    extra_one: Option<(&str, i64)>,
    extra_two: Option<(&str, i64)>,
    extra_three: Option<(&str, i64)>,
    extra_four: Option<(&str, i64)>,
    extra_five: Option<(&str, i64)>,
) -> OutputRecord {
    let mut record = OutputRecord::new();
    record.insert("path".to_string(), OutputValue::from(path));
    record.insert("action".to_string(), OutputValue::from(action));
    record.insert(
        "lines_inserted".to_string(),
        OutputValue::Integer(i64::try_from(count_lines(content)).unwrap_or(i64::MAX)),
    );

    for entry in [extra_one, extra_two, extra_three, extra_four, extra_five]
        .into_iter()
        .flatten()
    {
        record.insert(entry.0.to_string(), OutputValue::Integer(entry.1));
    }

    record
}

fn edit_output(mode: OutputMode, record: OutputRecord, text: String) -> Output {
    match mode {
        OutputMode::Text => Output::text(format!("{text}\n")),
        OutputMode::Json | OutputMode::Xml => Output::Value(OutputValue::from(record)),
    }
}

fn render_command_help(signature: &CommandSignature) -> String {
    let mut lines = Vec::new();
    lines.push(format!("Command: {}", signature.name));
    lines.push(signature.description.to_string());
    lines.push(String::new());
    lines.push(format!("Usage: {}", usage_line(signature)));

    if !signature.positionals.is_empty() {
        lines.push(String::new());
        lines.push("Arguments:".to_string());
        for positional in &signature.positionals {
            let requirement = if positional.required {
                "required"
            } else {
                "optional"
            };
            let suffix = if positional.variadic { "..." } else { "" };
            lines.push(format!(
                "  {}{} ({requirement}, {}) - {}",
                positional.name,
                suffix,
                arg_type_label(&positional.kind),
                positional.description
            ));
        }
    }

    if !signature.flags.is_empty() {
        lines.push(String::new());
        lines.push("Flags:".to_string());
        for flag in &signature.flags {
            let short = flag
                .short
                .map(|value| format!("-{value}, "))
                .unwrap_or_default();
            let type_label = match &flag.kind {
                FlagKind::Switch => "switch".to_string(),
                FlagKind::Value(kind) => arg_type_label(kind),
            };
            lines.push(format!(
                "  {short}--{} ({type_label}) - {}",
                flag.long, flag.description
            ));
        }
    }

    if !signature.examples.is_empty() {
        lines.push(String::new());
        lines.push("Examples:".to_string());
        for example in &signature.examples {
            lines.push(format!("  {example}"));
        }
    }

    lines.join("\n")
}

fn usage_line(signature: &CommandSignature) -> String {
    let mut parts = vec![signature.name.to_string()];

    if !signature.flags.is_empty() {
        parts.push("[flags]".to_string());
    }

    for positional in &signature.positionals {
        let rendered = if positional.variadic {
            format!("[{}...]", positional.name)
        } else if positional.required {
            format!("<{}>", positional.name)
        } else {
            format!("[{}]", positional.name)
        };
        parts.push(rendered);
    }

    parts.join(" ")
}

fn arg_type_label(kind: &ArgType) -> String {
    match kind {
        ArgType::Enum(values) => format!("Enum({})", values.join("|")),
        other => other.label().to_string(),
    }
}

fn command_schema_value(signature: &CommandSignature) -> OutputValue {
    let mut command = OutputRecord::new();
    command.insert("name".to_string(), OutputValue::from(signature.name));
    command.insert(
        "description".to_string(),
        OutputValue::from(signature.description),
    );
    command.insert(
        "positional".to_string(),
        OutputValue::from(
            signature
                .positionals
                .iter()
                .map(positional_schema_value)
                .collect::<Vec<_>>(),
        ),
    );
    command.insert(
        "flags".to_string(),
        OutputValue::from(
            signature
                .flags
                .iter()
                .map(flag_schema_value)
                .collect::<Vec<_>>(),
        ),
    );
    command.insert(
        "examples".to_string(),
        OutputValue::from(
            signature
                .examples
                .iter()
                .map(|example| OutputValue::from(*example))
                .collect::<Vec<_>>(),
        ),
    );

    OutputValue::from(command)
}

fn positional_schema_value(positional: &PositionalArg) -> OutputValue {
    let mut schema = OutputRecord::new();
    schema.insert("name".to_string(), OutputValue::from(positional.name));
    schema.insert(
        "type".to_string(),
        OutputValue::from(arg_type_label(&positional.kind)),
    );
    schema.insert(
        "required".to_string(),
        OutputValue::from(positional.required),
    );
    schema.insert(
        "variadic".to_string(),
        OutputValue::from(positional.variadic),
    );
    schema.insert(
        "description".to_string(),
        OutputValue::from(positional.description),
    );
    OutputValue::from(schema)
}

fn flag_schema_value(flag: &FlagArg) -> OutputValue {
    let mut schema = OutputRecord::new();
    schema.insert("long".to_string(), OutputValue::from(flag.long));
    schema.insert(
        "short".to_string(),
        match flag.short {
            Some(value) => OutputValue::from(value.to_string()),
            None => OutputValue::Null,
        },
    );
    schema.insert(
        "type".to_string(),
        OutputValue::from(match &flag.kind {
            FlagKind::Switch => "Bool".to_string(),
            FlagKind::Value(kind) => arg_type_label(kind),
        }),
    );
    schema.insert(
        "description".to_string(),
        OutputValue::from(flag.description),
    );
    OutputValue::from(schema)
}

fn which_output(command: &str, registry: &CommandRegistry, policy: &CapabilityPolicy) -> String {
    if registry.get(command).is_some() {
        return format!("{command}: builtin");
    }

    match find_on_path(command) {
        Some(path) if policy.command_allowed(command) => display_path(&path),
        Some(path) => format!(
            "{} (present on PATH but blocked by policy)",
            display_path(&path)
        ),
        None => format!("{command}: not found"),
    }
}

fn find_on_path(command: &str) -> Option<PathBuf> {
    if command.contains(std::path::MAIN_SEPARATOR) {
        let path = PathBuf::from(command);
        return path.is_file().then_some(path);
    }

    let paths = env::var_os("PATH")?;
    let candidates = windows_candidates(command);

    for base in env::split_paths(&paths) {
        for candidate in &candidates {
            let path = base.join(candidate);
            if path.is_file() {
                return Some(path);
            }
        }
    }

    None
}

#[cfg(windows)]
fn windows_candidates(command: &str) -> Vec<String> {
    let path = Path::new(command);
    if path.extension().is_some() {
        return vec![command.to_string()];
    }

    let extensions = env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string());
    let mut candidates = Vec::new();
    candidates.push(command.to_string());

    for extension in extensions.split(';').filter(|entry| !entry.is_empty()) {
        candidates.push(format!("{command}{extension}"));
    }

    candidates
}

#[cfg(not(windows))]
fn windows_candidates(command: &str) -> Vec<String> {
    vec![command.to_string()]
}

#[cfg(test)]
mod tests {
    use super::{BuiltinOutcome, execute};
    use crate::{
        command::CommandOutcome,
        output::{Output, OutputMode},
        parser::ParsedCommand,
    };
    use std::{
        fs,
        path::{Path, PathBuf},
        time::{SystemTime, UNIX_EPOCH},
    };

    struct TestDirs {
        base: PathBuf,
        root: PathBuf,
    }

    impl TestDirs {
        fn new() -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system time should be after epoch")
                .as_nanos();

            let base = std::env::temp_dir().join(format!("tsh-builtins-{nonce}"));
            let root = base.join("root");
            fs::create_dir_all(&root).expect("root directory should be created");

            Self { base, root }
        }
    }

    impl Drop for TestDirs {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.base);
        }
    }

    fn canonical(path: &Path) -> PathBuf {
        path.canonicalize().expect("path should canonicalize")
    }

    #[test]
    fn dispatches_pwd_through_the_command_registry() {
        let workspace_root = std::env::current_dir()
            .expect("current directory should be available")
            .canonicalize()
            .expect("current directory should canonicalize");
        let policy = crate::capability::CapabilityPolicy::from_env(workspace_root.clone());
        let mut cwd = policy.workspace_root().to_path_buf();
        let command = ParsedCommand {
            program: "pwd".to_string(),
            args: vec!["--json".to_string()],
        };

        let outcome = execute(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("pwd should execute successfully");

        match outcome {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                output_mode,
            } => {
                assert_eq!(output_mode, OutputMode::Json);
                assert_eq!(text, "/\n");
            }
            _ => panic!("pwd should execute through the new command registry"),
        }
    }

    #[test]
    fn exports_help_schema_in_json_mode() {
        let workspace_root = std::env::current_dir()
            .expect("current directory should be available")
            .canonicalize()
            .expect("current directory should canonicalize");
        let policy = crate::capability::CapabilityPolicy::from_env(workspace_root.clone());
        let mut cwd = policy.workspace_root().to_path_buf();
        let command = ParsedCommand {
            program: "help".to_string(),
            args: vec!["--json".to_string()],
        };

        let outcome = execute(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("help should execute successfully");

        match outcome {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(schema)),
                output_mode,
            } => {
                assert_eq!(output_mode, OutputMode::Json);
                let rendered = Output::Value(schema)
                    .render(OutputMode::Json)
                    .expect("schema should render")
                    .expect("schema should produce json");
                assert!(rendered.contains("\"commands\""));
                assert!(rendered.contains("\"name\": \"pwd\""));
                assert!(rendered.contains("\"flags\""));
            }
            _ => panic!("help should export a structured schema in json mode"),
        }
    }

    #[test]
    fn exports_single_command_help_schema_in_xml_mode() {
        let workspace_root = std::env::current_dir()
            .expect("current directory should be available")
            .canonicalize()
            .expect("current directory should canonicalize");
        let policy = crate::capability::CapabilityPolicy::from_env(workspace_root.clone());
        let mut cwd = policy.workspace_root().to_path_buf();
        let command = ParsedCommand {
            program: "help".to_string(),
            args: vec!["pwd".to_string(), "--xml".to_string()],
        };

        let outcome = execute(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("help should execute successfully");

        match outcome {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(schema)),
                output_mode,
            } => {
                assert_eq!(output_mode, OutputMode::Xml);
                let rendered = Output::Value(schema)
                    .render(OutputMode::Xml)
                    .expect("schema should render")
                    .expect("schema should produce xml");
                assert!(rendered.contains("<command>"));
                assert!(rendered.contains("<name>pwd</name>"));
            }
            _ => panic!("help should export a single command schema in xml mode"),
        }
    }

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

        let error = execute(&command, &mut cwd, &policy, OutputMode::Text)
            .expect_err("non-utf8 file should be rejected");

        assert!(error.contains("InvalidEncoding"));
        assert!(error.contains("offset: 2"));
        assert!(error.contains("invalid.txt"));
    }

    #[test]
    fn writes_new_files_and_creates_parent_directories() {
        let dirs = TestDirs::new();
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "write".to_string(),
            args: vec!["nested/file.txt".to_string(), "hello\n".to_string()],
        };

        let outcome =
            execute(&command, &mut cwd, &policy, OutputMode::Text).expect("write should succeed");

        match outcome {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => assert!(text.contains("wrote /nested/file.txt")),
            _ => panic!("write should return a text summary"),
        }

        let written = fs::read_to_string(dirs.root.join("nested").join("file.txt"))
            .expect("written file should exist");
        assert_eq!(written, "hello\n");
    }

    #[test]
    fn inserts_content_before_the_requested_line() {
        let dirs = TestDirs::new();
        let file = dirs.root.join("insert.txt");
        fs::write(&file, "a\nb\nc\n").expect("fixture should be written");

        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "insert".to_string(),
            args: vec![
                "insert.txt".to_string(),
                "2".to_string(),
                "x\ny\n".to_string(),
            ],
        };

        execute(&command, &mut cwd, &policy, OutputMode::Text).expect("insert should succeed");

        let content = fs::read_to_string(&file).expect("updated file should be readable");
        assert_eq!(content, "a\nx\ny\nb\nc\n");
    }

    #[test]
    fn replaces_line_ranges_in_existing_files() {
        let dirs = TestDirs::new();
        let file = dirs.root.join("replace.txt");
        fs::write(&file, "a\nb\nc\n").expect("fixture should be written");

        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "replace".to_string(),
            args: vec![
                "replace.txt".to_string(),
                "2".to_string(),
                "3".to_string(),
                "x\ny\n".to_string(),
            ],
        };

        execute(&command, &mut cwd, &policy, OutputMode::Text).expect("replace should succeed");

        let content = fs::read_to_string(&file).expect("updated file should be readable");
        assert_eq!(content, "a\nx\ny\n");
    }

    #[test]
    fn replace_reports_structured_output_in_json_mode() {
        let dirs = TestDirs::new();
        let file = dirs.root.join("replace.json.txt");
        fs::write(&file, "a\nb\n").expect("fixture should be written");

        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "replace".to_string(),
            args: vec![
                "replace.json.txt".to_string(),
                "2".to_string(),
                "2".to_string(),
                "z\n".to_string(),
                "--json".to_string(),
            ],
        };

        let outcome =
            execute(&command, &mut cwd, &policy, OutputMode::Text).expect("replace should succeed");

        match outcome {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(schema)),
                output_mode,
            } => {
                assert_eq!(output_mode, OutputMode::Json);
                let rendered = Output::Value(schema)
                    .render(OutputMode::Json)
                    .expect("schema should render")
                    .expect("schema should produce json");
                assert!(rendered.contains("\"action\": \"replace\""));
                assert!(rendered.contains("\"path\": \"/replace.json.txt\""));
            }
            _ => panic!("replace should produce structured output in json mode"),
        }
    }

    #[test]
    fn dry_run_delete_does_not_modify_files() {
        let dirs = TestDirs::new();
        let file = dirs.root.join("delete.txt");
        fs::write(&file, "a\nb\nc\n").expect("fixture should be written");

        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "delete".to_string(),
            args: vec![
                "delete.txt".to_string(),
                "1".to_string(),
                "2".to_string(),
                "--dry-run".to_string(),
            ],
        };

        let outcome = execute(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("delete dry-run should succeed");

        match outcome {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => assert!(text.contains("[dry-run] would delete /delete.txt lines 1-2")),
            _ => panic!("delete dry-run should return a text summary"),
        }

        let content = fs::read_to_string(&file).expect("fixture should be readable");
        assert_eq!(content, "a\nb\nc\n");
    }

    #[test]
    fn rejects_inline_content_and_stdin_together() {
        let dirs = TestDirs::new();
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "write".to_string(),
            args: vec![
                "file.txt".to_string(),
                "content".to_string(),
                "--stdin".to_string(),
            ],
        };

        let error = execute(&command, &mut cwd, &policy, OutputMode::Text)
            .expect_err("stdin and inline content should conflict");
        assert!(error.contains("mutually exclusive"));
    }
}
