use crate::{
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    edit_state::UndoEntry,
    output::{Output, OutputMode, OutputRecord, OutputValue},
    text_io,
    typed_args::ArgType,
};
use serde::Deserialize;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

pub(crate) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(WriteCommand))?;
    registry.register(Box::new(InsertCommand))?;
    registry.register(Box::new(ReplaceCommand))?;
    registry.register(Box::new(DeleteCommand))?;
    registry.register(Box::new(UndoCommand))?;
    registry.register(Box::new(PatchCommand))?;
    registry.register(Box::new(ApplyEditsCommand))?;
    Ok(())
}

struct WriteCommand;
struct InsertCommand;
struct ReplaceCommand;
struct DeleteCommand;
struct UndoCommand;
struct PatchCommand;
struct ApplyEditsCommand;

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
        let path = ctx
            .policy
            .resolve_path_for_write(ctx.cwd.as_path(), Some(target))?;
        let display_path = ctx.display_path(&path);
        let snapshot = snapshot_for_path(&path, &display_path)?;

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
        ctx.edit_state.record_snapshot(path, snapshot);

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
            .resolve_existing_path_for_write(ctx.cwd.as_path(), Some(target))?;
        let display_path = ctx.display_path(&path);
        let snapshot = snapshot_for_path(&path, &display_path)?;
        let original = text_io::read_text_file(&path, &display_path)?;
        let updated = apply_insert(&original, line, &content);
        fs::write(&path, updated.as_bytes())
            .map_err(|error| format!("failed to write '{display_path}': {error}"))?;
        ctx.edit_state.record_snapshot(path, snapshot);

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
            .resolve_existing_path_for_write(ctx.cwd.as_path(), Some(target))?;
        let display_path = ctx.display_path(&path);
        let snapshot = snapshot_for_path(&path, &display_path)?;
        let original = text_io::read_text_file(&path, &display_path)?;
        let original_line_count = count_lines(&original);
        ensure_line_range(start, end, original_line_count, &display_path)?;
        let updated = apply_replace(&original, start, end, &content);

        if !ctx.args.flag_enabled("dry-run") {
            fs::write(&path, updated.as_bytes())
                .map_err(|error| format!("failed to write '{display_path}': {error}"))?;
            ctx.edit_state.record_snapshot(path, snapshot);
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
            .resolve_existing_path_for_write(ctx.cwd.as_path(), Some(target))?;
        let display_path = ctx.display_path(&path);
        let snapshot = snapshot_for_path(&path, &display_path)?;
        let original = text_io::read_text_file(&path, &display_path)?;
        let original_line_count = count_lines(&original);
        ensure_line_range(start, end, original_line_count, &display_path)?;
        let updated = apply_replace(&original, start, end, "");

        if !ctx.args.flag_enabled("dry-run") {
            fs::write(&path, updated.as_bytes())
                .map_err(|error| format!("failed to write '{display_path}': {error}"))?;
            ctx.edit_state.record_snapshot(path, snapshot);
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

impl Command for UndoCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("undo", "undo the last edit for a file")
            .with_positionals(vec![PositionalArg::required(
                "path",
                ArgType::Path,
                "target file",
            )])
            .with_examples(vec!["undo src/main.rs"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let target = ctx
            .args
            .string("path")
            .expect("typed arguments guarantee required path");
        let path = ctx
            .policy
            .resolve_path_for_write(ctx.cwd.as_path(), Some(target))?;
        let display_path = ctx.display_path(&path);
        let snapshot = ctx
            .edit_state
            .take_snapshot(&path)
            .ok_or_else(|| format!("nothing to undo for {display_path}"))?;

        let restored_lines = match snapshot {
            UndoEntry::Missing => {
                if path.exists() {
                    fs::remove_file(&path)
                        .map_err(|error| format!("failed to remove '{display_path}': {error}"))?;
                }
                0
            }
            UndoEntry::Text(content) => {
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent).map_err(|error| {
                        format!("failed to create parent directory for '{display_path}': {error}")
                    })?;
                }
                fs::write(&path, content.as_bytes())
                    .map_err(|error| format!("failed to restore '{display_path}': {error}"))?;
                count_lines(&content)
            }
        };

        let mut summary = OutputRecord::new();
        summary.insert("path".to_string(), OutputValue::from(display_path.clone()));
        summary.insert("action".to_string(), OutputValue::from("undo"));
        summary.insert(
            "restored_lines".to_string(),
            OutputValue::Integer(i64::try_from(restored_lines).unwrap_or(i64::MAX)),
        );

        Ok(CommandOutcome::Continue(edit_output(
            ctx.output_mode,
            summary,
            format!("undone {display_path} (restored to {restored_lines} lines)"),
        )))
    }
}

impl Command for PatchCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("patch", "apply a unified diff patch to a file")
            .with_positionals(vec![PositionalArg::required(
                "path",
                ArgType::Path,
                "target file",
            )])
            .with_flags(vec![
                FlagArg::switch("stdin", None, "read patch content from stdin"),
                FlagArg::switch("dry-run", None, "preview the patch without writing"),
                FlagArg::value("fuzz", None, ArgType::Int, "context search tolerance"),
            ])
            .with_examples(vec![
                "patch src/main.rs --stdin",
                "patch src/main.rs --dry-run --stdin",
            ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let diff = resolve_patch_content(ctx)?;
        let fuzz = match ctx.args.int("fuzz") {
            Some(value) => parse_non_negative_int(value, "fuzz")?,
            None => 0,
        };
        let target = ctx
            .args
            .string("path")
            .expect("typed arguments guarantee required path");
        let path = ctx
            .policy
            .resolve_existing_path_for_write(ctx.cwd.as_path(), Some(target))?;
        let display_path = ctx.display_path(&path);
        let original = text_io::read_text_file(&path, &display_path)?;
        let snapshot = snapshot_for_path(&path, &display_path)?;
        let patch = parse_unified_diff(&diff)?;
        let applied = apply_unified_patch(&original, &patch, fuzz)?;

        if !ctx.args.flag_enabled("dry-run") {
            ctx.edit_state.record_snapshot(path.clone(), snapshot);
            fs::write(&path, applied.content.as_bytes())
                .map_err(|error| format!("failed to write '{display_path}': {error}"))?;
        }

        let mut summary = OutputRecord::new();
        summary.insert("path".to_string(), OutputValue::from(display_path.clone()));
        summary.insert(
            "hunks_applied".to_string(),
            OutputValue::Integer(i64::try_from(applied.hunks_applied).unwrap_or(i64::MAX)),
        );
        summary.insert(
            "lines_added".to_string(),
            OutputValue::Integer(i64::try_from(applied.lines_added).unwrap_or(i64::MAX)),
        );
        summary.insert(
            "lines_removed".to_string(),
            OutputValue::Integer(i64::try_from(applied.lines_removed).unwrap_or(i64::MAX)),
        );
        summary.insert(
            "action".to_string(),
            OutputValue::from(if ctx.args.flag_enabled("dry-run") {
                "patch-dry-run"
            } else {
                "patch"
            }),
        );

        let text = if ctx.args.flag_enabled("dry-run") {
            format!(
                "[dry-run] would patch {display_path} ({} hunks, {} lines added, {} lines removed)",
                applied.hunks_applied, applied.lines_added, applied.lines_removed
            )
        } else {
            format!(
                "patched {display_path} ({} hunks applied, {} lines added, {} lines removed)",
                applied.hunks_applied, applied.lines_added, applied.lines_removed
            )
        };

        Ok(CommandOutcome::Continue(edit_output(
            ctx.output_mode,
            summary,
            text,
        )))
    }
}

impl Command for ApplyEditsCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("apply-edits", "apply a batch of edits atomically")
            .with_positionals(vec![PositionalArg::required(
                "json_path",
                ArgType::Path,
                "JSON file containing edits",
            )])
            .with_flags(vec![FlagArg::switch(
                "dry-run",
                None,
                "preview the batch without writing",
            )])
            .with_examples(vec![
                "apply-edits edits.json",
                "apply-edits edits.json --dry-run",
            ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let target = ctx
            .args
            .string("json_path")
            .expect("typed arguments guarantee required path");
        let json_path = ctx
            .policy
            .resolve_existing_path(ctx.cwd.as_path(), Some(target))?;
        let json_display_path = ctx.display_path(&json_path);
        let json_content = text_io::read_text_file(&json_path, &json_display_path)?;
        let batch: ApplyEditsRequest = serde_json::from_str(&json_content)
            .map_err(|error| format!("failed to parse '{json_display_path}': {error}"))?;

        let mut working = WorkingTree::new(ctx.policy, ctx.cwd.as_path())?;
        let mut results = Vec::new();
        for (index, edit) in batch.edits.iter().enumerate() {
            let result = working.apply_batch_edit(edit).map_err(|error| {
                format!(
                    "edit failed, all changes rolled back\n  failed at: edit #{} ({})\n  reason: {}",
                    index + 1,
                    describe_batch_edit(edit),
                    error
                )
            })?;
            results.push(result);
        }

        if !ctx.args.flag_enabled("dry-run") {
            working.commit(ctx.edit_state)?;
        }

        let result_values = results
            .iter()
            .map(|result| {
                let mut record = OutputRecord::new();
                record.insert("path".to_string(), OutputValue::from(result.path.as_str()));
                record.insert(
                    "action".to_string(),
                    OutputValue::from(result.action.as_str()),
                );
                record.insert("ok".to_string(), OutputValue::from(true));
                OutputValue::from(record)
            })
            .collect::<Vec<_>>();

        let mut summary = OutputRecord::new();
        summary.insert(
            "edits_applied".to_string(),
            OutputValue::Integer(i64::try_from(results.len()).unwrap_or(i64::MAX)),
        );
        summary.insert("results".to_string(), OutputValue::from(result_values));
        summary.insert(
            "action".to_string(),
            OutputValue::from(if ctx.args.flag_enabled("dry-run") {
                "apply-edits-dry-run"
            } else {
                "apply-edits"
            }),
        );

        let mut lines = vec![if ctx.args.flag_enabled("dry-run") {
            format!("[dry-run] would apply {} edits:", results.len())
        } else {
            format!("applied {} edits:", results.len())
        }];
        for result in &results {
            lines.push(format!("  {} {}", result.action, result.path));
        }

        Ok(CommandOutcome::Continue(edit_output(
            ctx.output_mode,
            summary,
            lines.join("\n"),
        )))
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

fn parse_non_negative_int(value: i64, field_name: &str) -> Result<usize, String> {
    if value < 0 {
        return Err(format!("{field_name} must be zero or a positive integer"));
    }
    usize::try_from(value).map_err(|_| format!("{field_name} is too large"))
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

fn resolve_patch_content(ctx: &CommandContext<'_>) -> Result<String, String> {
    if ctx.args.flag_enabled("stdin") || ctx.stdin.is_some() {
        return ctx
            .stdin
            .map(str::to_string)
            .ok_or_else(|| "patch requires stdin diff content".to_string());
    }
    Err("patch requires --stdin diff content".to_string())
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

fn snapshot_for_path(path: &Path, display_path: &str) -> Result<UndoEntry, String> {
    match text_io::read_optional_text_file(path, display_path)? {
        Some(content) => Ok(UndoEntry::Text(content)),
        None => Ok(UndoEntry::Missing),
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

#[derive(Debug, Deserialize)]
struct ApplyEditsRequest {
    edits: Vec<BatchEdit>,
}

#[derive(Debug, Deserialize)]
struct BatchEdit {
    path: String,
    action: String,
    start: Option<i64>,
    end: Option<i64>,
    line: Option<i64>,
    content: Option<String>,
}

#[derive(Debug)]
struct BatchEditResult {
    path: String,
    action: String,
}

struct WorkingFile {
    display_path: String,
    original: UndoEntry,
    current: UndoEntry,
}

struct WorkingTree<'a> {
    policy: &'a crate::capability::CapabilityPolicy,
    cwd: &'a Path,
    files: HashMap<PathBuf, WorkingFile>,
}

impl<'a> WorkingTree<'a> {
    fn new(policy: &'a crate::capability::CapabilityPolicy, cwd: &'a Path) -> Result<Self, String> {
        Ok(Self {
            policy,
            cwd,
            files: HashMap::new(),
        })
    }

    fn apply_batch_edit(&mut self, edit: &BatchEdit) -> Result<BatchEditResult, String> {
        let action = edit.action.as_str();
        match action {
            "write" => {
                let path = self
                    .policy
                    .resolve_path_for_write(self.cwd, Some(edit.path.as_str()))?;
                let content = edit.content.clone().unwrap_or_default();
                self.ensure_loaded(&path)?;
                let file = self.files.get_mut(&path).expect("file should be loaded");
                file.current = UndoEntry::Text(content);
            }
            "insert" => {
                let path = self
                    .policy
                    .resolve_path_for_write(self.cwd, Some(edit.path.as_str()))?;
                let line = parse_insert_line(
                    edit.line
                        .ok_or_else(|| "insert edit requires 'line'".to_string())?,
                )?;
                let content = edit.content.clone().unwrap_or_default();
                self.ensure_loaded(&path)?;
                let file = self.files.get_mut(&path).expect("file should be loaded");
                let current_text = file
                    .current_text()
                    .ok_or_else(|| "insert requires an existing text file".to_string())?;
                file.current = UndoEntry::Text(apply_insert(&current_text, line, &content));
            }
            "replace" => {
                let path = self
                    .policy
                    .resolve_path_for_write(self.cwd, Some(edit.path.as_str()))?;
                let start = parse_positive_line_number(
                    edit.start
                        .ok_or_else(|| "replace edit requires 'start'".to_string())?,
                    "start",
                )?;
                let end = parse_positive_line_number(
                    edit.end
                        .ok_or_else(|| "replace edit requires 'end'".to_string())?,
                    "end",
                )?;
                let content = edit.content.clone().unwrap_or_default();
                self.ensure_loaded(&path)?;
                let file = self.files.get_mut(&path).expect("file should be loaded");
                let current_text = file
                    .current_text()
                    .ok_or_else(|| "replace requires an existing text file".to_string())?;
                ensure_line_range(start, end, count_lines(&current_text), &file.display_path)?;
                file.current = UndoEntry::Text(apply_replace(&current_text, start, end, &content));
            }
            "delete" => {
                let path = self
                    .policy
                    .resolve_path_for_write(self.cwd, Some(edit.path.as_str()))?;
                let start = parse_positive_line_number(
                    edit.start
                        .ok_or_else(|| "delete edit requires 'start'".to_string())?,
                    "start",
                )?;
                let end = parse_positive_line_number(
                    edit.end
                        .ok_or_else(|| "delete edit requires 'end'".to_string())?,
                    "end",
                )?;
                self.ensure_loaded(&path)?;
                let file = self.files.get_mut(&path).expect("file should be loaded");
                let current_text = file
                    .current_text()
                    .ok_or_else(|| "delete requires an existing text file".to_string())?;
                ensure_line_range(start, end, count_lines(&current_text), &file.display_path)?;
                file.current = UndoEntry::Text(apply_replace(&current_text, start, end, ""));
            }
            "delete_file" => {
                let path = self
                    .policy
                    .resolve_path_for_write(self.cwd, Some(edit.path.as_str()))?;
                self.ensure_loaded(&path)?;
                let file = self.files.get_mut(&path).expect("file should be loaded");
                file.current = UndoEntry::Missing;
            }
            _ => return Err(format!("unsupported edit action '{action}'")),
        }

        Ok(BatchEditResult {
            path: self.display_path_for(edit.path.as_str())?,
            action: action.to_string(),
        })
    }

    fn commit(self, edit_state: &mut crate::edit_state::EditState) -> Result<(), String> {
        for (path, file) in self.files {
            edit_state.record_snapshot(path.clone(), file.original.clone());
            match file.current {
                UndoEntry::Missing => {
                    if path.exists() {
                        fs::remove_file(&path).map_err(|error| {
                            format!("failed to remove '{}': {error}", file.display_path)
                        })?;
                    }
                }
                UndoEntry::Text(content) => {
                    if let Some(parent) = path.parent() {
                        fs::create_dir_all(parent).map_err(|error| {
                            format!(
                                "failed to create parent directory for '{}': {error}",
                                file.display_path
                            )
                        })?;
                    }
                    fs::write(&path, content.as_bytes()).map_err(|error| {
                        format!("failed to write '{}': {error}", file.display_path)
                    })?;
                }
            }
        }
        Ok(())
    }

    fn ensure_loaded(&mut self, path: &Path) -> Result<(), String> {
        if self.files.contains_key(path) {
            return Ok(());
        }
        let display_path = self.display_path(path);
        let original = snapshot_for_path(path, &display_path)?;
        self.files.insert(
            path.to_path_buf(),
            WorkingFile {
                display_path,
                current: original.clone(),
                original,
            },
        );
        Ok(())
    }

    fn display_path(&self, path: &Path) -> String {
        match path.strip_prefix(self.policy.workspace_root()) {
            Ok(relative) if relative.as_os_str().is_empty() => "/".to_string(),
            Ok(relative) => format!("/{}", relative.to_string_lossy().replace('\\', "/")),
            Err(_) => crate::capability::display_path(path),
        }
    }

    fn display_path_for(&self, raw: &str) -> Result<String, String> {
        let path = self.policy.resolve_path(self.cwd, Some(raw))?;
        Ok(self.display_path(&path))
    }
}

impl WorkingFile {
    fn current_text(&self) -> Option<String> {
        match &self.current {
            UndoEntry::Text(content) => Some(content.clone()),
            UndoEntry::Missing => None,
        }
    }
}

#[derive(Debug)]
struct ParsedPatch {
    hunks: Vec<ParsedHunk>,
}

#[derive(Debug)]
struct ParsedHunk {
    old_start: usize,
    lines: Vec<PatchLine>,
}

#[derive(Debug, Clone)]
enum PatchLine {
    Context(String),
    Remove(String),
    Add(String),
}

#[derive(Debug)]
struct AppliedPatch {
    content: String,
    hunks_applied: usize,
    lines_added: usize,
    lines_removed: usize,
}

fn parse_unified_diff(diff: &str) -> Result<ParsedPatch, String> {
    let mut hunks = Vec::new();
    let mut lines = diff.lines().peekable();
    while let Some(line) = lines.next() {
        if !line.starts_with("@@") {
            continue;
        }
        let (old_start, _old_count) = parse_hunk_header(line)?;
        let mut hunk_lines = Vec::new();
        while let Some(next) = lines.peek().copied() {
            if next.starts_with("@@") {
                break;
            }
            let current = lines.next().expect("peeked line should exist");
            if current == r"\ No newline at end of file" {
                continue;
            }
            let (prefix, content) = current.split_at(1);
            match prefix {
                " " => hunk_lines.push(PatchLine::Context(content.to_string())),
                "-" => hunk_lines.push(PatchLine::Remove(content.to_string())),
                "+" => hunk_lines.push(PatchLine::Add(content.to_string())),
                _ => return Err(format!("unsupported patch line '{current}'")),
            }
        }
        hunks.push(ParsedHunk {
            old_start,
            lines: hunk_lines,
        });
    }
    if hunks.is_empty() {
        return Err("patch did not contain any hunks".to_string());
    }
    Ok(ParsedPatch { hunks })
}

fn parse_hunk_header(header: &str) -> Result<(usize, usize), String> {
    let trimmed = header
        .strip_prefix("@@ -")
        .ok_or_else(|| format!("invalid hunk header '{header}'"))?;
    let (ranges, _) = trimmed
        .split_once(" @@")
        .ok_or_else(|| format!("invalid hunk header '{header}'"))?;
    let (old_part, _) = ranges
        .split_once(" +")
        .ok_or_else(|| format!("invalid hunk header '{header}'"))?;
    parse_hunk_range(old_part)
}

fn parse_hunk_range(range: &str) -> Result<(usize, usize), String> {
    let (start, count) = match range.split_once(',') {
        Some((start, count)) => (start, count),
        None => (range, "1"),
    };
    let start = start
        .parse::<usize>()
        .map_err(|_| format!("invalid hunk start '{start}'"))?;
    let count = count
        .parse::<usize>()
        .map_err(|_| format!("invalid hunk count '{count}'"))?;
    Ok((start, count))
}

fn apply_unified_patch(
    original: &str,
    patch: &ParsedPatch,
    fuzz: usize,
) -> Result<AppliedPatch, String> {
    let (mut lines, trailing_newline) = split_lines_preserve_trailing(original);
    let mut line_offset: isize = 0;
    let mut lines_added = 0usize;
    let mut lines_removed = 0usize;

    for hunk in &patch.hunks {
        let expected_index = if line_offset.is_negative() {
            hunk.old_start
                .saturating_sub(1)
                .saturating_sub(line_offset.unsigned_abs())
        } else {
            hunk.old_start
                .saturating_sub(1)
                .saturating_add(line_offset as usize)
        };
        let match_index = find_hunk_match(&lines, hunk, expected_index, fuzz)
            .ok_or_else(|| format!("failed to match hunk near line {}", hunk.old_start))?;

        let removal_len = hunk
            .lines
            .iter()
            .filter(|line| matches!(line, PatchLine::Context(_) | PatchLine::Remove(_)))
            .count();
        let replacement = hunk
            .lines
            .iter()
            .filter_map(|line| match line {
                PatchLine::Context(value) | PatchLine::Add(value) => Some(value.clone()),
                PatchLine::Remove(_) => None,
            })
            .collect::<Vec<_>>();

        lines_added += hunk
            .lines
            .iter()
            .filter(|line| matches!(line, PatchLine::Add(_)))
            .count();
        lines_removed += hunk
            .lines
            .iter()
            .filter(|line| matches!(line, PatchLine::Remove(_)))
            .count();

        lines.splice(
            match_index..(match_index + removal_len),
            replacement.clone(),
        );
        line_offset += replacement.len() as isize - removal_len as isize;
    }

    Ok(AppliedPatch {
        content: join_lines(&lines, trailing_newline),
        hunks_applied: patch.hunks.len(),
        lines_added,
        lines_removed,
    })
}

fn find_hunk_match(
    lines: &[String],
    hunk: &ParsedHunk,
    expected_index: usize,
    fuzz: usize,
) -> Option<usize> {
    let pattern = hunk
        .lines
        .iter()
        .filter_map(|line| match line {
            PatchLine::Context(value) | PatchLine::Remove(value) => Some(value.as_str()),
            PatchLine::Add(_) => None,
        })
        .collect::<Vec<_>>();

    let search_start = expected_index.saturating_sub(fuzz);
    let search_end = expected_index.saturating_add(fuzz).min(lines.len());

    (search_start..=search_end)
        .find(|candidate| {
            if candidate + pattern.len() > lines.len() {
                return false;
            }
            pattern
                .iter()
                .enumerate()
                .all(|(offset, value)| lines[*candidate + offset] == *value)
        })
        .or_else(|| {
            if pattern.is_empty() && expected_index <= lines.len() {
                Some(expected_index.min(lines.len()))
            } else {
                None
            }
        })
}

fn describe_batch_edit(edit: &BatchEdit) -> String {
    match edit.action.as_str() {
        "replace" => format!(
            "replace {} lines {}-{}",
            edit.path,
            edit.start.unwrap_or_default(),
            edit.end.unwrap_or_default()
        ),
        "insert" => format!(
            "insert {} at line {}",
            edit.path,
            edit.line.unwrap_or_default()
        ),
        "delete" => format!(
            "delete {} lines {}-{}",
            edit.path,
            edit.start.unwrap_or_default(),
            edit.end.unwrap_or_default()
        ),
        "write" => format!("write {}", edit.path),
        "delete_file" => format!("delete_file {}", edit.path),
        other => format!("{other} {}", edit.path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        builtins::test_support::{TestDirs, canonical, execute_once, execute_with_input},
        edit_state::EditState,
        output::OutputMode,
        parser::ParsedCommand,
    };
    use std::fs;

    #[test]
    fn writes_new_files_and_creates_parent_directories() {
        let dirs = TestDirs::new();
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "write".to_string(),
            args: vec!["nested/file.txt".to_string(), "hello\n".to_string()],
        };
        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("write should succeed");
        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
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
        execute_once(&command, &mut cwd, &policy, OutputMode::Text).expect("insert should succeed");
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
        execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("replace should succeed");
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
        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("replace should succeed");
        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(schema)),
                output_mode,
                ..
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
        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("delete dry-run should succeed");
        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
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
        let error = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect_err("stdin and inline content should conflict");
        assert!(error.contains("mutually exclusive"));
    }

    #[test]
    fn undo_restores_the_previous_file_contents() {
        let dirs = TestDirs::new();
        let file = dirs.root.join("undo.txt");
        fs::write(&file, "a\nb\nc\n").expect("fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut edit_state = EditState::new();
        let mut cwd = canonical(&dirs.root);
        execute_with_input(
            &ParsedCommand {
                program: "replace".to_string(),
                args: vec![
                    "undo.txt".to_string(),
                    "2".to_string(),
                    "2".to_string(),
                    "x\n".to_string(),
                ],
            },
            &mut cwd,
            &policy,
            OutputMode::Text,
            &mut edit_state,
            None,
        )
        .expect("replace should succeed");
        execute_with_input(
            &ParsedCommand {
                program: "undo".to_string(),
                args: vec!["undo.txt".to_string()],
            },
            &mut cwd,
            &policy,
            OutputMode::Text,
            &mut edit_state,
            None,
        )
        .expect("undo should succeed");
        let content = fs::read_to_string(&file).expect("restored file should be readable");
        assert_eq!(content, "a\nb\nc\n");
    }

    #[test]
    fn patch_applies_unified_diff_from_stdin() {
        let dirs = TestDirs::new();
        let file = dirs.root.join("patch.txt");
        fs::write(&file, "a\nb\nc\n").expect("fixture should be written");
        let diff = "@@ -2,1 +2,1 @@\n-b\n+x\n";
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut edit_state = EditState::new();
        let mut cwd = canonical(&dirs.root);
        execute_with_input(
            &ParsedCommand {
                program: "patch".to_string(),
                args: vec!["patch.txt".to_string(), "--stdin".to_string()],
            },
            &mut cwd,
            &policy,
            OutputMode::Text,
            &mut edit_state,
            Some(diff),
        )
        .expect("patch should succeed");
        let content = fs::read_to_string(&file).expect("patched file should be readable");
        assert_eq!(content, "a\nx\nc\n");
    }

    #[test]
    fn apply_edits_applies_multiple_changes_atomically() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("main.txt"), "a\nb\n").expect("main fixture should be written");
        let json = r#"{
  "edits": [
    {"path": "main.txt", "action": "replace", "start": 2, "end": 2, "content": "x\n"},
    {"path": "extra.txt", "action": "write", "content": "hello\n"}
  ]
}"#;
        fs::write(dirs.root.join("edits.json"), json).expect("batch fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut edit_state = EditState::new();
        let mut cwd = canonical(&dirs.root);
        execute_with_input(
            &ParsedCommand {
                program: "apply-edits".to_string(),
                args: vec!["edits.json".to_string()],
            },
            &mut cwd,
            &policy,
            OutputMode::Text,
            &mut edit_state,
            None,
        )
        .expect("apply-edits should succeed");
        assert_eq!(
            fs::read_to_string(dirs.root.join("main.txt")).expect("main file should be readable"),
            "a\nx\n"
        );
        assert_eq!(
            fs::read_to_string(dirs.root.join("extra.txt")).expect("extra file should be readable"),
            "hello\n"
        );
    }

    #[test]
    fn apply_edits_rolls_back_when_any_edit_fails() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("main.txt"), "a\nb\n").expect("main fixture should be written");
        let json = r#"{
  "edits": [
    {"path": "main.txt", "action": "replace", "start": 2, "end": 2, "content": "x\n"},
    {"path": "main.txt", "action": "delete", "start": 9, "end": 9}
  ]
}"#;
        fs::write(dirs.root.join("rollback.json"), json)
            .expect("rollback fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut edit_state = EditState::new();
        let mut cwd = canonical(&dirs.root);
        let error = execute_with_input(
            &ParsedCommand {
                program: "apply-edits".to_string(),
                args: vec!["rollback.json".to_string()],
            },
            &mut cwd,
            &policy,
            OutputMode::Text,
            &mut edit_state,
            None,
        )
        .expect_err("apply-edits should fail when one edit is invalid");
        assert!(error.contains("all changes rolled back"));
        assert_eq!(
            fs::read_to_string(dirs.root.join("main.txt")).expect("main file should be readable"),
            "a\nb\n"
        );
    }
}
