use crate::{
    capability::{CapabilityPolicy, display_path},
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        FlagKind, PositionalArg,
    },
    edit_state::{EditState, UndoEntry},
    output::{Output, OutputMode, OutputRecord, OutputValue},
    parser::ParsedCommand,
    text_io,
    typed_args::{self, ArgType},
};
use globset::{Glob, GlobSet, GlobSetBuilder};
use ignore::WalkBuilder;
use regex::RegexBuilder;
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashMap},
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
    edit_state: &mut EditState,
) -> Result<BuiltinOutcome, String> {
    execute_with_stdin(command, cwd, policy, default_output_mode, edit_state, None)
}

fn execute_with_stdin(
    command: &ParsedCommand,
    cwd: &mut PathBuf,
    policy: &CapabilityPolicy,
    default_output_mode: OutputMode,
    edit_state: &mut EditState,
    stdin: Option<&str>,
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
        edit_state,
        stdin,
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
    registry.register(Box::new(UndoCommand))?;
    registry.register(Box::new(PatchCommand))?;
    registry.register(Box::new(ApplyEditsCommand))?;
    registry.register(Box::new(GrepCommand::new("grep")))?;
    registry.register(Box::new(GrepCommand::new("rg")))?;
    registry.register(Box::new(FindCommand))?;
    registry.register(Box::new(TreeCommand))?;
    registry.register(Box::new(OutlineCommand))?;
    registry.register(Box::new(DiffCommand))?;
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

struct UndoCommand;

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
        let path = ctx.policy.resolve_path(ctx.cwd.as_path(), Some(target))?;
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

struct PatchCommand;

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
            .resolve_existing_path(ctx.cwd.as_path(), Some(target))?;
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

struct ApplyEditsCommand;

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

struct GrepCommand {
    name: &'static str,
}

impl GrepCommand {
    fn new(name: &'static str) -> Self {
        Self { name }
    }
}

impl Command for GrepCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new(self.name, "search file contents")
            .with_positionals(vec![
                PositionalArg::required("pattern", ArgType::String, "search pattern"),
                PositionalArg::remaining("paths", ArgType::Path, "search paths"),
            ])
            .with_flags(vec![
                FlagArg::switch("ignore-case", Some('i'), "match without case sensitivity"),
                FlagArg::switch("fixed", Some('F'), "treat the pattern as a literal"),
                FlagArg::switch("word", Some('w'), "match whole words only"),
                FlagArg::switch("line-regexp", Some('x'), "match whole lines only"),
                FlagArg::switch("files-only", Some('l'), "print matching file paths only"),
                FlagArg::switch(
                    "files-without-match",
                    None,
                    "print non-matching file paths only",
                ),
                FlagArg::switch("count", Some('c'), "print match counts per file"),
                FlagArg::value(
                    "context",
                    Some('C'),
                    ArgType::Int,
                    "context lines before and after matches",
                ),
                FlagArg::value(
                    "after",
                    Some('A'),
                    ArgType::Int,
                    "lines of trailing context",
                ),
                FlagArg::value(
                    "before",
                    Some('B'),
                    ArgType::Int,
                    "lines of leading context",
                ),
                FlagArg::switch("column", None, "include the match column"),
                FlagArg::switch("hidden", None, "include hidden files"),
                FlagArg::value("max-count", None, ArgType::Int, "maximum matches per file"),
                FlagArg::value("max-depth", None, ArgType::Int, "maximum search depth"),
                FlagArg::value(
                    "include",
                    None,
                    ArgType::String,
                    "include only matching globs",
                ),
                FlagArg::value("exclude", None, ArgType::String, "exclude matching globs"),
                FlagArg::value(
                    "glob",
                    Some('g'),
                    ArgType::String,
                    "include or exclude glob",
                ),
                FlagArg::value(
                    "sort",
                    None,
                    ArgType::Enum(&["none", "path"]),
                    "sort output",
                ),
                FlagArg::value(
                    "sortr",
                    None,
                    ArgType::Enum(&["none", "path"]),
                    "reverse sort output",
                ),
            ])
            .with_examples(vec![
                "grep \"fn main\" src",
                "grep -i \"todo\" --include \"*.rs\"",
                "rg -F \"exact string\" README.md",
            ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let options = SearchOptions::from_context(ctx)?;
        let results = run_search(ctx, &options)?;
        Ok(CommandOutcome::Continue(render_search_output(
            ctx.output_mode,
            &results,
            &options,
        )))
    }
}

struct FindCommand;

impl Command for FindCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("find", "find files and directories")
            .with_positionals(vec![PositionalArg::optional(
                "path",
                ArgType::Path,
                "search root",
            )])
            .with_flags(vec![
                FlagArg::value("name", None, ArgType::String, "file name glob"),
                FlagArg::value("type", None, ArgType::Enum(&["f", "d"]), "entry type"),
                FlagArg::value("ext", None, ArgType::String, "file extension without dot"),
                FlagArg::value("max-depth", Some('L'), ArgType::Int, "maximum search depth"),
                FlagArg::value(
                    "size",
                    None,
                    ArgType::String,
                    "size filter such as +10K or -1M",
                ),
            ])
            .with_examples(vec![
                "find . --name \"*.rs\"",
                "find src --type f --ext rs",
                "find . --type d --max-depth 2",
            ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let options = FindOptions::from_context(ctx)?;
        let entries = collect_find_entries(ctx, &options)?;
        Ok(CommandOutcome::Continue(render_find_output(
            ctx.output_mode,
            &entries,
        )))
    }
}

struct TreeCommand;

impl Command for TreeCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("tree", "display a directory tree")
            .with_positionals(vec![PositionalArg::optional(
                "path",
                ArgType::Path,
                "tree root",
            )])
            .with_flags(vec![
                FlagArg::value("depth", Some('L'), ArgType::Int, "maximum depth"),
                FlagArg::value("ignore", Some('I'), ArgType::String, "ignore glob"),
                FlagArg::switch("dirs-only", Some('d'), "show only directories"),
                FlagArg::switch("size", Some('s'), "show file sizes"),
            ])
            .with_examples(vec!["tree", "tree src -L 2", "tree --dirs-only"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let options = TreeOptions::from_context(ctx)?;
        let root = build_tree(ctx, &options)?;
        Ok(CommandOutcome::Continue(render_tree_output(
            ctx.output_mode,
            &root,
            options.show_size,
        )))
    }
}

struct OutlineCommand;

impl Command for OutlineCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("outline", "show a top-level file outline")
            .with_positionals(vec![PositionalArg::required(
                "path",
                ArgType::Path,
                "target source file",
            )])
            .with_flags(vec![
                FlagArg::value(
                    "lang",
                    None,
                    ArgType::Enum(&["auto", "rust", "ts", "js", "go"]),
                    "source language",
                ),
                FlagArg::switch("include-nested", None, "include nested definitions"),
                FlagArg::value("kinds", None, ArgType::String, "comma-separated kinds"),
                FlagArg::value("limit", None, ArgType::Int, "maximum number of symbols"),
            ])
            .with_examples(vec![
                "outline src/parser.rs",
                "outline src/parser.rs --lang rust",
                "outline src/main.ts --kinds function,class",
            ])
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
        let language = detect_outline_language(ctx, &path)?;
        let kinds = parse_outline_kinds(ctx.args.string("kinds"));
        let limit = ctx
            .args
            .int("limit")
            .map(|value| parse_non_negative_int(value, "limit"))
            .transpose()?;
        let include_nested = ctx.args.flag_enabled("include-nested");
        let mut symbols = extract_outline_symbols(&content, &language, include_nested);

        if !kinds.is_empty() {
            symbols.retain(|symbol| kinds.iter().any(|kind| kind == &symbol.kind));
        }
        if let Some(limit) = limit {
            symbols.truncate(limit);
        }

        Ok(CommandOutcome::Continue(render_outline_output(
            ctx.output_mode,
            &display_path,
            &language,
            &symbols,
        )))
    }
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

fn resolve_patch_content(ctx: &CommandContext<'_>) -> Result<String, String> {
    if ctx.args.flag_enabled("stdin") || ctx.stdin.is_some() {
        return ctx
            .stdin
            .map(str::to_string)
            .ok_or_else(|| "patch requires stdin diff content".to_string());
    }

    Err("patch requires --stdin diff content".to_string())
}

fn parse_non_negative_int(value: i64, field_name: &str) -> Result<usize, String> {
    if value < 0 {
        return Err(format!("{field_name} must be zero or a positive integer"));
    }

    usize::try_from(value).map_err(|_| format!("{field_name} is too large"))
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

struct SearchOptions {
    pattern: String,
    paths: Vec<String>,
    fixed: bool,
    ignore_case: bool,
    word: bool,
    line_regexp: bool,
    files_only: bool,
    files_without_match: bool,
    count: bool,
    before: usize,
    after: usize,
    column: bool,
    hidden: bool,
    max_count: Option<usize>,
    max_depth: Option<usize>,
    include_globs: Vec<String>,
    exclude_globs: Vec<String>,
    reverse_sort: bool,
    sort_path: bool,
}

struct SearchResults {
    matches: Vec<SearchMatch>,
    file_counts: Vec<FileCount>,
    files: Vec<String>,
    files_without_match: Vec<String>,
}

struct FindOptions {
    root: Option<String>,
    name_glob: Option<String>,
    entry_type: Option<String>,
    ext: Option<String>,
    max_depth: Option<usize>,
    size_filter: Option<SizeFilter>,
}

struct FindEntry {
    path: String,
    entry_type: &'static str,
    size: Option<u64>,
}

struct TreeOptions {
    root: Option<String>,
    depth: usize,
    ignore_glob: Option<String>,
    dirs_only: bool,
    show_size: bool,
}

#[derive(Clone, Copy)]
enum SizeComparison {
    GreaterThan,
    LessThan,
    Equal,
}

struct SizeFilter {
    comparison: SizeComparison,
    bytes: u64,
}

#[derive(Clone)]
struct TreeNode {
    name: String,
    entry_type: &'static str,
    size: Option<u64>,
    children: Vec<TreeNode>,
}

#[derive(Clone)]
struct OutlineSymbol {
    line: usize,
    kind: String,
    name: String,
    parent: Option<String>,
}

#[derive(Clone)]
struct DiffHunk {
    old_start: usize,
    old_lines: usize,
    new_start: usize,
    new_lines: usize,
    changes: Vec<DiffChange>,
}

#[derive(Clone)]
struct DiffChange {
    change_type: &'static str,
    old_line: Option<usize>,
    new_line: Option<usize>,
    content: String,
}

struct DiffResult {
    hunks: Vec<DiffHunk>,
    lines_added: usize,
    lines_removed: usize,
}

struct SearchMatch {
    path: String,
    line: usize,
    column: Option<usize>,
    content: String,
    before: Vec<ContextLine>,
    after: Vec<ContextLine>,
}

struct ContextLine {
    line: usize,
    content: String,
}

struct FileCount {
    path: String,
    count: usize,
}

impl SearchOptions {
    fn from_context(ctx: &CommandContext<'_>) -> Result<Self, String> {
        let pattern = ctx
            .args
            .string("pattern")
            .expect("typed arguments guarantee required pattern")
            .to_string();
        let mut before = 0usize;
        let mut after = 0usize;

        if let Some(context) = ctx.args.int("context") {
            let context = parse_non_negative_int(context, "context")?;
            before = context;
            after = context;
        }
        if let Some(value) = ctx.args.int("before") {
            before = parse_non_negative_int(value, "before")?;
        }
        if let Some(value) = ctx.args.int("after") {
            after = parse_non_negative_int(value, "after")?;
        }

        let mut include_globs = Vec::new();
        let mut exclude_globs = Vec::new();

        if let Some(glob) = ctx.args.string("include") {
            include_globs.push(glob.to_string());
        }
        if let Some(glob) = ctx.args.string("exclude") {
            exclude_globs.push(glob.to_string());
        }
        if let Some(glob) = ctx.args.string("glob") {
            if let Some(value) = glob.strip_prefix('!') {
                exclude_globs.push(value.to_string());
            } else {
                include_globs.push(glob.to_string());
            }
        }

        Ok(Self {
            pattern,
            paths: ctx
                .args
                .strings("paths")
                .unwrap_or_default()
                .into_iter()
                .map(ToOwned::to_owned)
                .collect(),
            fixed: ctx.args.flag_enabled("fixed"),
            ignore_case: ctx.args.flag_enabled("ignore-case"),
            word: ctx.args.flag_enabled("word"),
            line_regexp: ctx.args.flag_enabled("line-regexp"),
            files_only: ctx.args.flag_enabled("files-only"),
            files_without_match: ctx.args.flag_enabled("files-without-match"),
            count: ctx.args.flag_enabled("count"),
            before,
            after,
            column: ctx.args.flag_enabled("column"),
            hidden: ctx.args.flag_enabled("hidden"),
            max_count: ctx
                .args
                .int("max-count")
                .map(|value| parse_non_negative_int(value, "max-count"))
                .transpose()?,
            max_depth: ctx
                .args
                .int("max-depth")
                .map(|value| parse_non_negative_int(value, "max-depth"))
                .transpose()?,
            include_globs,
            exclude_globs,
            reverse_sort: ctx.args.string("sortr") == Some("path"),
            sort_path: ctx.args.string("sort") == Some("path")
                || ctx.args.string("sortr") == Some("path"),
        })
    }
}

impl FindOptions {
    fn from_context(ctx: &CommandContext<'_>) -> Result<Self, String> {
        Ok(Self {
            root: ctx.args.string("path").map(ToOwned::to_owned),
            name_glob: ctx.args.string("name").map(ToOwned::to_owned),
            entry_type: ctx.args.string("type").map(ToOwned::to_owned),
            ext: ctx.args.string("ext").map(ToOwned::to_owned),
            max_depth: ctx
                .args
                .int("max-depth")
                .map(|value| parse_non_negative_int(value, "max-depth"))
                .transpose()?,
            size_filter: ctx.args.string("size").map(parse_size_filter).transpose()?,
        })
    }
}

impl TreeOptions {
    fn from_context(ctx: &CommandContext<'_>) -> Result<Self, String> {
        Ok(Self {
            root: ctx.args.string("path").map(ToOwned::to_owned),
            depth: match ctx.args.int("depth") {
                Some(value) => parse_non_negative_int(value, "depth")?,
                None => 3,
            },
            ignore_glob: ctx.args.string("ignore").map(ToOwned::to_owned),
            dirs_only: ctx.args.flag_enabled("dirs-only"),
            show_size: ctx.args.flag_enabled("size"),
        })
    }
}

fn detect_outline_language(ctx: &CommandContext<'_>, path: &Path) -> Result<String, String> {
    if let Some(language) = ctx.args.string("lang") {
        if language != "auto" {
            return Ok(language.to_string());
        }
    }

    match path.extension().and_then(|value| value.to_str()) {
        Some("rs") => Ok("rust".to_string()),
        Some("ts") => Ok("ts".to_string()),
        Some("js") => Ok("js".to_string()),
        Some("go") => Ok("go".to_string()),
        Some(other) => Err(format!(
            "unsupported language for outline\n  file: {}\n  detected: {other}\n  supported: rust, ts, js, go",
            display_path(path)
        )),
        None => Err(format!(
            "unsupported language for outline\n  file: {}\n  detected: unknown\n  supported: rust, ts, js, go",
            display_path(path)
        )),
    }
}

fn parse_outline_kinds(raw: Option<&str>) -> Vec<String> {
    raw.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|kind| !kind.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn run_search(ctx: &CommandContext<'_>, options: &SearchOptions) -> Result<SearchResults, String> {
    let regex = build_search_regex(options)?;
    let filter = build_search_filter(options)?;
    let search_paths = if options.paths.is_empty() {
        vec![ctx.cwd.clone()]
    } else {
        options
            .paths
            .iter()
            .map(|path| {
                ctx.policy
                    .resolve_existing_path(ctx.cwd.as_path(), Some(path))
            })
            .collect::<Result<Vec<_>, _>>()?
    };

    let mut files = collect_search_files(ctx, options, &search_paths, filter.as_ref())?;
    if options.sort_path {
        files.sort_by(|left, right| left.display_path.cmp(&right.display_path));
        if options.reverse_sort {
            files.reverse();
        }
    }

    let mut results = SearchResults {
        matches: Vec::new(),
        file_counts: Vec::new(),
        files: Vec::new(),
        files_without_match: Vec::new(),
    };

    for candidate in files {
        let bytes = match fs::read(&candidate.path) {
            Ok(bytes) => bytes,
            Err(error) => {
                return Err(format!(
                    "failed to read '{}': {error}",
                    candidate.display_path
                ));
            }
        };

        let content = match String::from_utf8(bytes) {
            Ok(content) => content,
            Err(_) => continue,
        };

        let file_matches = search_file(&candidate.display_path, &content, &regex, options);

        if options.files_only {
            if !file_matches.is_empty() {
                results.files.push(candidate.display_path);
            }
            continue;
        }

        if options.files_without_match {
            if file_matches.is_empty() {
                results.files_without_match.push(candidate.display_path);
            }
            continue;
        }

        if options.count {
            if !file_matches.is_empty() {
                results.file_counts.push(FileCount {
                    path: candidate.display_path,
                    count: file_matches.len(),
                });
            }
            continue;
        }

        results.matches.extend(file_matches);
    }

    Ok(results)
}

fn build_search_regex(options: &SearchOptions) -> Result<regex::Regex, String> {
    let mut pattern = if options.fixed {
        regex::escape(&options.pattern)
    } else {
        options.pattern.clone()
    };

    if options.word {
        pattern = format!(r"\b(?:{pattern})\b");
    }
    if options.line_regexp {
        pattern = format!(r"^(?:{pattern})$");
    }

    RegexBuilder::new(&pattern)
        .case_insensitive(options.ignore_case)
        .build()
        .map_err(|error| format!("invalid search pattern '{}': {error}", options.pattern))
}

fn build_search_filter(options: &SearchOptions) -> Result<Option<GlobSetPair>, String> {
    if options.include_globs.is_empty() && options.exclude_globs.is_empty() {
        return Ok(None);
    }

    let include = if options.include_globs.is_empty() {
        None
    } else {
        Some(build_globset(&options.include_globs)?)
    };
    let exclude = if options.exclude_globs.is_empty() {
        None
    } else {
        Some(build_globset(&options.exclude_globs)?)
    };

    Ok(Some(GlobSetPair { include, exclude }))
}

fn build_globset(patterns: &[String]) -> Result<GlobSet, String> {
    let mut builder = GlobSetBuilder::new();
    for pattern in patterns {
        builder
            .add(Glob::new(pattern).map_err(|error| format!("invalid glob '{pattern}': {error}"))?);
    }
    builder
        .build()
        .map_err(|error| format!("failed to build globset: {error}"))
}

struct GlobSetPair {
    include: Option<GlobSet>,
    exclude: Option<GlobSet>,
}

struct SearchFileCandidate {
    path: PathBuf,
    display_path: String,
}

fn collect_search_files(
    ctx: &CommandContext<'_>,
    options: &SearchOptions,
    roots: &[PathBuf],
    filter: Option<&GlobSetPair>,
) -> Result<Vec<SearchFileCandidate>, String> {
    let mut seen = BTreeMap::new();

    for root in roots {
        if root.is_file() {
            let display_path = ctx.display_path(root);
            if should_include_search_path(&display_path, filter) {
                seen.insert(
                    display_path.clone(),
                    SearchFileCandidate {
                        path: root.clone(),
                        display_path,
                    },
                );
            }
            continue;
        }

        let mut builder = WalkBuilder::new(root);
        builder.hidden(!options.hidden);
        builder.git_ignore(true);
        builder.git_exclude(true);
        builder.git_global(true);
        builder.ignore(true);
        if let Some(depth) = options.max_depth {
            builder.max_depth(Some(depth));
        }

        for entry in builder.build() {
            let entry = entry.map_err(|error| format!("search walk failed: {error}"))?;
            if !entry
                .file_type()
                .map(|kind| kind.is_file())
                .unwrap_or(false)
            {
                continue;
            }

            let path = entry.into_path();
            let display_path = ctx.display_path(&path);
            if !should_include_search_path(&display_path, filter) {
                continue;
            }

            seen.entry(display_path.clone())
                .or_insert(SearchFileCandidate { path, display_path });
        }
    }

    Ok(seen.into_values().collect())
}

fn should_include_search_path(display_path: &str, filter: Option<&GlobSetPair>) -> bool {
    let Some(filter) = filter else {
        return true;
    };

    let normalized = display_path.trim_start_matches('/');

    if let Some(exclude) = &filter.exclude {
        if exclude.is_match(normalized) {
            return false;
        }
    }

    if let Some(include) = &filter.include {
        return include.is_match(normalized);
    }

    true
}

fn search_file(
    display_path: &str,
    content: &str,
    regex: &regex::Regex,
    options: &SearchOptions,
) -> Vec<SearchMatch> {
    let lines = content.lines().map(ToOwned::to_owned).collect::<Vec<_>>();
    let mut matches = Vec::new();

    for (index, line) in lines.iter().enumerate() {
        if let Some(found) = regex.find(line) {
            let before = if options.before == 0 {
                Vec::new()
            } else {
                let start = index.saturating_sub(options.before);
                (start..index)
                    .map(|item| ContextLine {
                        line: item + 1,
                        content: lines[item].clone(),
                    })
                    .collect()
            };
            let after = if options.after == 0 {
                Vec::new()
            } else {
                let end = (index + 1 + options.after).min(lines.len());
                ((index + 1)..end)
                    .map(|item| ContextLine {
                        line: item + 1,
                        content: lines[item].clone(),
                    })
                    .collect()
            };

            matches.push(SearchMatch {
                path: display_path.to_string(),
                line: index + 1,
                column: options.column.then_some(found.start() + 1),
                content: line.clone(),
                before,
                after,
            });

            if let Some(max_count) = options.max_count {
                if matches.len() >= max_count {
                    break;
                }
            }
        }
    }

    matches
}

fn render_search_output(
    mode: OutputMode,
    results: &SearchResults,
    options: &SearchOptions,
) -> Output {
    match mode {
        OutputMode::Text => Output::text(render_search_text(results, options)),
        OutputMode::Json | OutputMode::Xml => Output::Value(render_search_value(results, options)),
    }
}

fn render_search_text(results: &SearchResults, options: &SearchOptions) -> String {
    let lines = if options.files_only {
        results.files.clone()
    } else if options.files_without_match {
        results.files_without_match.clone()
    } else if options.count {
        results
            .file_counts
            .iter()
            .map(|count| format!("{}:{}", count.path, count.count))
            .collect()
    } else {
        let mut rendered = Vec::new();
        for entry in &results.matches {
            for context in &entry.before {
                rendered.push(format!(
                    "{}-{}-{}",
                    entry.path, context.line, context.content
                ));
            }
            let core = match entry.column {
                Some(column) => {
                    format!("{}:{}:{}:{}", entry.path, entry.line, column, entry.content)
                }
                None => format!("{}:{}:{}", entry.path, entry.line, entry.content),
            };
            rendered.push(core);
            for context in &entry.after {
                rendered.push(format!(
                    "{}-{}-{}",
                    entry.path, context.line, context.content
                ));
            }
        }
        rendered
    };

    if lines.is_empty() {
        String::new()
    } else {
        format!("{}\n", lines.join("\n"))
    }
}

fn render_search_value(results: &SearchResults, options: &SearchOptions) -> OutputValue {
    let mut root = OutputRecord::new();

    if options.files_only {
        root.insert(
            "files".to_string(),
            OutputValue::from(
                results
                    .files
                    .iter()
                    .map(|path| OutputValue::from(path.as_str()))
                    .collect::<Vec<_>>(),
            ),
        );
        return OutputValue::from(root);
    }

    if options.files_without_match {
        root.insert(
            "files".to_string(),
            OutputValue::from(
                results
                    .files_without_match
                    .iter()
                    .map(|path| OutputValue::from(path.as_str()))
                    .collect::<Vec<_>>(),
            ),
        );
        return OutputValue::from(root);
    }

    if options.count {
        root.insert(
            "counts".to_string(),
            OutputValue::from(
                results
                    .file_counts
                    .iter()
                    .map(|count| {
                        let mut record = OutputRecord::new();
                        record.insert("path".to_string(), OutputValue::from(count.path.as_str()));
                        record.insert(
                            "count".to_string(),
                            OutputValue::Integer(i64::try_from(count.count).unwrap_or(i64::MAX)),
                        );
                        OutputValue::from(record)
                    })
                    .collect::<Vec<_>>(),
            ),
        );
        return OutputValue::from(root);
    }

    root.insert(
        "matches".to_string(),
        OutputValue::from(
            results
                .matches
                .iter()
                .map(|entry| {
                    let mut record = OutputRecord::new();
                    record.insert("path".to_string(), OutputValue::from(entry.path.as_str()));
                    record.insert(
                        "line".to_string(),
                        OutputValue::Integer(i64::try_from(entry.line).unwrap_or(i64::MAX)),
                    );
                    record.insert(
                        "column".to_string(),
                        match entry.column {
                            Some(value) => {
                                OutputValue::Integer(i64::try_from(value).unwrap_or(i64::MAX))
                            }
                            None => OutputValue::Null,
                        },
                    );
                    record.insert(
                        "content".to_string(),
                        OutputValue::from(entry.content.as_str()),
                    );
                    record.insert(
                        "before".to_string(),
                        OutputValue::from(
                            entry
                                .before
                                .iter()
                                .map(context_line_value)
                                .collect::<Vec<_>>(),
                        ),
                    );
                    record.insert(
                        "after".to_string(),
                        OutputValue::from(
                            entry
                                .after
                                .iter()
                                .map(context_line_value)
                                .collect::<Vec<_>>(),
                        ),
                    );
                    OutputValue::from(record)
                })
                .collect::<Vec<_>>(),
        ),
    );

    OutputValue::from(root)
}

fn context_line_value(line: &ContextLine) -> OutputValue {
    let mut record = OutputRecord::new();
    record.insert(
        "line".to_string(),
        OutputValue::Integer(i64::try_from(line.line).unwrap_or(i64::MAX)),
    );
    record.insert(
        "content".to_string(),
        OutputValue::from(line.content.as_str()),
    );
    OutputValue::from(record)
}

fn extract_outline_symbols(
    content: &str,
    language: &str,
    include_nested: bool,
) -> Vec<OutlineSymbol> {
    match language {
        "rust" => extract_rust_outline(content, include_nested),
        "ts" | "js" => extract_ts_like_outline(content, include_nested),
        "go" => extract_go_outline(content, include_nested),
        _ => Vec::new(),
    }
}

fn extract_rust_outline(content: &str, include_nested: bool) -> Vec<OutlineSymbol> {
    let mut symbols = Vec::new();
    let mut scope_depth = 0usize;

    for (index, line) in content.lines().enumerate() {
        let trimmed = line.trim_start();
        if include_nested || scope_depth == 0 {
            if let Some(name) = trimmed
                .strip_prefix("fn ")
                .and_then(parse_identifier_after_keyword)
            {
                symbols.push(OutlineSymbol {
                    line: index + 1,
                    kind: "function".to_string(),
                    name,
                    parent: None,
                });
            } else if let Some(name) = trimmed
                .strip_prefix("struct ")
                .and_then(parse_identifier_after_keyword)
            {
                symbols.push(OutlineSymbol {
                    line: index + 1,
                    kind: "struct".to_string(),
                    name,
                    parent: None,
                });
            } else if let Some(name) = trimmed
                .strip_prefix("enum ")
                .and_then(parse_identifier_after_keyword)
            {
                symbols.push(OutlineSymbol {
                    line: index + 1,
                    kind: "enum".to_string(),
                    name,
                    parent: None,
                });
            } else if let Some(name) = trimmed
                .strip_prefix("const ")
                .and_then(parse_identifier_after_keyword)
            {
                symbols.push(OutlineSymbol {
                    line: index + 1,
                    kind: "const".to_string(),
                    name,
                    parent: None,
                });
            } else if let Some(name) = trimmed
                .strip_prefix("type ")
                .and_then(parse_identifier_after_keyword)
            {
                symbols.push(OutlineSymbol {
                    line: index + 1,
                    kind: "type".to_string(),
                    name,
                    parent: None,
                });
            }
        }

        scope_depth = update_scope_depth(scope_depth, trimmed);
    }

    symbols
}

fn extract_ts_like_outline(content: &str, include_nested: bool) -> Vec<OutlineSymbol> {
    let mut symbols = Vec::new();
    let mut scope_depth = 0usize;

    for (index, line) in content.lines().enumerate() {
        let trimmed = line.trim_start();
        if include_nested || scope_depth == 0 {
            if let Some(name) = trimmed
                .strip_prefix("function ")
                .and_then(parse_identifier_after_keyword)
            {
                symbols.push(OutlineSymbol {
                    line: index + 1,
                    kind: "function".to_string(),
                    name,
                    parent: None,
                });
            } else if let Some(name) = trimmed
                .strip_prefix("class ")
                .and_then(parse_identifier_after_keyword)
            {
                symbols.push(OutlineSymbol {
                    line: index + 1,
                    kind: "class".to_string(),
                    name,
                    parent: None,
                });
            } else if let Some(name) = trimmed
                .strip_prefix("interface ")
                .and_then(parse_identifier_after_keyword)
            {
                symbols.push(OutlineSymbol {
                    line: index + 1,
                    kind: "interface".to_string(),
                    name,
                    parent: None,
                });
            } else if let Some(name) = trimmed
                .strip_prefix("const ")
                .and_then(parse_identifier_after_keyword)
            {
                symbols.push(OutlineSymbol {
                    line: index + 1,
                    kind: "const".to_string(),
                    name,
                    parent: None,
                });
            }
        }

        scope_depth = update_scope_depth(scope_depth, trimmed);
    }

    symbols
}

fn extract_go_outline(content: &str, include_nested: bool) -> Vec<OutlineSymbol> {
    let mut symbols = Vec::new();
    let mut scope_depth = 0usize;

    for (index, line) in content.lines().enumerate() {
        let trimmed = line.trim_start();
        if include_nested || scope_depth == 0 {
            if let Some(name) = trimmed.strip_prefix("func ").and_then(parse_go_func_name) {
                symbols.push(OutlineSymbol {
                    line: index + 1,
                    kind: "function".to_string(),
                    name,
                    parent: None,
                });
            } else if let Some(name) = trimmed
                .strip_prefix("type ")
                .and_then(parse_identifier_after_keyword)
            {
                symbols.push(OutlineSymbol {
                    line: index + 1,
                    kind: "type".to_string(),
                    name,
                    parent: None,
                });
            } else if let Some(name) = trimmed
                .strip_prefix("const ")
                .and_then(parse_identifier_after_keyword)
            {
                symbols.push(OutlineSymbol {
                    line: index + 1,
                    kind: "const".to_string(),
                    name,
                    parent: None,
                });
            }
        }

        scope_depth = update_scope_depth(scope_depth, trimmed);
    }

    symbols
}

fn parse_identifier_after_keyword(raw: &str) -> Option<String> {
    let identifier = raw
        .chars()
        .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
        .collect::<String>();
    (!identifier.is_empty()).then_some(identifier)
}

fn parse_go_func_name(raw: &str) -> Option<String> {
    if let Some(after_receiver) = raw.strip_prefix('(') {
        let receiver_end = after_receiver.find(')')?;
        return parse_identifier_after_keyword(
            after_receiver.get(receiver_end + 1..)?.trim_start(),
        );
    }

    parse_identifier_after_keyword(raw)
}

fn update_scope_depth(current: usize, line: &str) -> usize {
    let opens = line.chars().filter(|ch| *ch == '{').count();
    let closes = line.chars().filter(|ch| *ch == '}').count();
    current.saturating_add(opens).saturating_sub(closes)
}

fn render_outline_output(
    mode: OutputMode,
    path: &str,
    language: &str,
    symbols: &[OutlineSymbol],
) -> Output {
    match mode {
        OutputMode::Text => {
            let mut lines = vec![path.to_string()];
            for symbol in symbols {
                let parent = symbol
                    .parent
                    .as_ref()
                    .map(|value| format!(" parent={value}"))
                    .unwrap_or_default();
                lines.push(format!(
                    "  {:<4} {:<9} {}{}",
                    symbol.line, symbol.kind, symbol.name, parent
                ));
            }
            Output::text(format!("{}\n", lines.join("\n")))
        }
        OutputMode::Json | OutputMode::Xml => {
            let mut root = OutputRecord::new();
            root.insert("path".to_string(), OutputValue::from(path));
            root.insert("language".to_string(), OutputValue::from(language));
            root.insert(
                "symbols".to_string(),
                OutputValue::from(
                    symbols
                        .iter()
                        .map(|symbol| {
                            let mut record = OutputRecord::new();
                            record.insert(
                                "line".to_string(),
                                OutputValue::Integer(
                                    i64::try_from(symbol.line).unwrap_or(i64::MAX),
                                ),
                            );
                            record.insert(
                                "kind".to_string(),
                                OutputValue::from(symbol.kind.as_str()),
                            );
                            record.insert(
                                "name".to_string(),
                                OutputValue::from(symbol.name.as_str()),
                            );
                            record.insert(
                                "parent".to_string(),
                                symbol
                                    .parent
                                    .as_ref()
                                    .map(|value| OutputValue::from(value.as_str()))
                                    .unwrap_or(OutputValue::Null),
                            );
                            OutputValue::from(record)
                        })
                        .collect::<Vec<_>>(),
                ),
            );
            Output::Value(OutputValue::from(root))
        }
    }
}

fn build_diff(old_content: &str, new_content: &str, context: usize) -> DiffResult {
    let old_lines = old_content
        .lines()
        .map(ToOwned::to_owned)
        .collect::<Vec<_>>();
    let new_lines = new_content
        .lines()
        .map(ToOwned::to_owned)
        .collect::<Vec<_>>();
    let lcs = build_lcs_table(&old_lines, &new_lines);
    let ops = diff_operations(&old_lines, &new_lines, &lcs);
    build_diff_hunks(&ops, context)
}

fn build_lcs_table(old_lines: &[String], new_lines: &[String]) -> Vec<Vec<usize>> {
    let mut table = vec![vec![0; new_lines.len() + 1]; old_lines.len() + 1];
    for i in (0..old_lines.len()).rev() {
        for j in (0..new_lines.len()).rev() {
            table[i][j] = if old_lines[i] == new_lines[j] {
                table[i + 1][j + 1] + 1
            } else {
                table[i + 1][j].max(table[i][j + 1])
            };
        }
    }
    table
}

#[derive(Clone)]
enum DiffOp {
    Equal(String, usize, usize),
    Delete(String, usize),
    Insert(String, usize),
}

fn diff_operations(old_lines: &[String], new_lines: &[String], lcs: &[Vec<usize>]) -> Vec<DiffOp> {
    let mut ops = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);

    while i < old_lines.len() && j < new_lines.len() {
        if old_lines[i] == new_lines[j] {
            ops.push(DiffOp::Equal(old_lines[i].clone(), i + 1, j + 1));
            i += 1;
            j += 1;
        } else if lcs[i + 1][j] >= lcs[i][j + 1] {
            ops.push(DiffOp::Delete(old_lines[i].clone(), i + 1));
            i += 1;
        } else {
            ops.push(DiffOp::Insert(new_lines[j].clone(), j + 1));
            j += 1;
        }
    }

    while i < old_lines.len() {
        ops.push(DiffOp::Delete(old_lines[i].clone(), i + 1));
        i += 1;
    }
    while j < new_lines.len() {
        ops.push(DiffOp::Insert(new_lines[j].clone(), j + 1));
        j += 1;
    }

    ops
}

fn build_diff_hunks(ops: &[DiffOp], context: usize) -> DiffResult {
    let mut change_indices = Vec::new();
    let mut lines_added = 0usize;
    let mut lines_removed = 0usize;

    for (index, op) in ops.iter().enumerate() {
        match op {
            DiffOp::Equal(_, _, _) => {}
            DiffOp::Delete(_, _) => {
                change_indices.push(index);
                lines_removed += 1;
            }
            DiffOp::Insert(_, _) => {
                change_indices.push(index);
                lines_added += 1;
            }
        }
    }

    if change_indices.is_empty() {
        return DiffResult {
            hunks: Vec::new(),
            lines_added,
            lines_removed,
        };
    }

    let mut ranges = Vec::new();
    let mut start = change_indices[0].saturating_sub(context);
    let mut end = (change_indices[0] + context + 1).min(ops.len());

    for &index in change_indices.iter().skip(1) {
        let candidate_start = index.saturating_sub(context);
        let candidate_end = (index + context + 1).min(ops.len());
        if candidate_start <= end {
            end = end.max(candidate_end);
        } else {
            ranges.push((start, end));
            start = candidate_start;
            end = candidate_end;
        }
    }
    ranges.push((start, end));

    let hunks = ranges
        .into_iter()
        .map(|(start, end)| {
            let slice = &ops[start..end];
            let old_start = slice
                .iter()
                .find_map(|op| match op {
                    DiffOp::Equal(_, old, _) | DiffOp::Delete(_, old) => Some(*old),
                    DiffOp::Insert(_, _) => None,
                })
                .unwrap_or(1);
            let new_start = slice
                .iter()
                .find_map(|op| match op {
                    DiffOp::Equal(_, _, new) | DiffOp::Insert(_, new) => Some(*new),
                    DiffOp::Delete(_, _) => None,
                })
                .unwrap_or(1);

            let mut changes = Vec::new();
            let mut old_lines = 0usize;
            let mut new_lines = 0usize;

            for op in slice {
                match op {
                    DiffOp::Equal(content, old, new) => {
                        old_lines += 1;
                        new_lines += 1;
                        changes.push(DiffChange {
                            change_type: "context",
                            old_line: Some(*old),
                            new_line: Some(*new),
                            content: content.clone(),
                        });
                    }
                    DiffOp::Delete(content, old) => {
                        old_lines += 1;
                        changes.push(DiffChange {
                            change_type: "delete",
                            old_line: Some(*old),
                            new_line: None,
                            content: content.clone(),
                        });
                    }
                    DiffOp::Insert(content, new) => {
                        new_lines += 1;
                        changes.push(DiffChange {
                            change_type: "insert",
                            old_line: None,
                            new_line: Some(*new),
                            content: content.clone(),
                        });
                    }
                }
            }

            DiffHunk {
                old_start,
                old_lines,
                new_start,
                new_lines,
                changes,
            }
        })
        .collect::<Vec<_>>();

    DiffResult {
        hunks,
        lines_added,
        lines_removed,
    }
}

fn render_diff_stat_output(
    mode: OutputMode,
    file1: &str,
    file2: &str,
    lines_added: usize,
    lines_removed: usize,
) -> Output {
    match mode {
        OutputMode::Text => Output::text(format!(
            "{file1} -> {file2}: {lines_added} insertion{}, {lines_removed} deletion{}\n",
            if lines_added == 1 { "" } else { "s" },
            if lines_removed == 1 { "" } else { "s" }
        )),
        OutputMode::Json | OutputMode::Xml => {
            let mut root = OutputRecord::new();
            root.insert("file1".to_string(), OutputValue::from(file1));
            root.insert("file2".to_string(), OutputValue::from(file2));
            root.insert(
                "lines_added".to_string(),
                OutputValue::Integer(i64::try_from(lines_added).unwrap_or(i64::MAX)),
            );
            root.insert(
                "lines_removed".to_string(),
                OutputValue::Integer(i64::try_from(lines_removed).unwrap_or(i64::MAX)),
            );
            root.insert("stat".to_string(), OutputValue::from(true));
            Output::Value(OutputValue::from(root))
        }
    }
}

fn render_diff_output(mode: OutputMode, file1: &str, file2: &str, hunks: &[DiffHunk]) -> Output {
    match mode {
        OutputMode::Text => {
            let mut lines = vec![format!("--- a{file1}"), format!("+++ b{file2}")];
            for hunk in hunks {
                lines.push(format!(
                    "@@ -{},{} +{},{} @@",
                    hunk.old_start, hunk.old_lines, hunk.new_start, hunk.new_lines
                ));
                for change in &hunk.changes {
                    let prefix = match change.change_type {
                        "context" => ' ',
                        "delete" => '-',
                        "insert" => '+',
                        _ => '?',
                    };
                    lines.push(format!("{prefix}{}", change.content));
                }
            }
            Output::text(format!("{}\n", lines.join("\n")))
        }
        OutputMode::Json | OutputMode::Xml => {
            let mut root = OutputRecord::new();
            root.insert("file1".to_string(), OutputValue::from(file1));
            root.insert("file2".to_string(), OutputValue::from(file2));
            root.insert(
                "hunks".to_string(),
                OutputValue::from(
                    hunks
                        .iter()
                        .map(|hunk| {
                            let mut record = OutputRecord::new();
                            record.insert(
                                "old_start".to_string(),
                                OutputValue::Integer(
                                    i64::try_from(hunk.old_start).unwrap_or(i64::MAX),
                                ),
                            );
                            record.insert(
                                "old_lines".to_string(),
                                OutputValue::Integer(
                                    i64::try_from(hunk.old_lines).unwrap_or(i64::MAX),
                                ),
                            );
                            record.insert(
                                "new_start".to_string(),
                                OutputValue::Integer(
                                    i64::try_from(hunk.new_start).unwrap_or(i64::MAX),
                                ),
                            );
                            record.insert(
                                "new_lines".to_string(),
                                OutputValue::Integer(
                                    i64::try_from(hunk.new_lines).unwrap_or(i64::MAX),
                                ),
                            );
                            record.insert(
                                "changes".to_string(),
                                OutputValue::from(
                                    hunk.changes
                                        .iter()
                                        .map(|change| {
                                            let mut inner = OutputRecord::new();
                                            inner.insert(
                                                "type".to_string(),
                                                OutputValue::from(change.change_type),
                                            );
                                            inner.insert(
                                                "old_line".to_string(),
                                                change
                                                    .old_line
                                                    .map(|value| {
                                                        OutputValue::Integer(
                                                            i64::try_from(value)
                                                                .unwrap_or(i64::MAX),
                                                        )
                                                    })
                                                    .unwrap_or(OutputValue::Null),
                                            );
                                            inner.insert(
                                                "new_line".to_string(),
                                                change
                                                    .new_line
                                                    .map(|value| {
                                                        OutputValue::Integer(
                                                            i64::try_from(value)
                                                                .unwrap_or(i64::MAX),
                                                        )
                                                    })
                                                    .unwrap_or(OutputValue::Null),
                                            );
                                            inner.insert(
                                                "content".to_string(),
                                                OutputValue::from(change.content.as_str()),
                                            );
                                            OutputValue::from(inner)
                                        })
                                        .collect::<Vec<_>>(),
                                ),
                            );
                            OutputValue::from(record)
                        })
                        .collect::<Vec<_>>(),
                ),
            );
            Output::Value(OutputValue::from(root))
        }
    }
}

fn collect_find_entries(
    ctx: &CommandContext<'_>,
    options: &FindOptions,
) -> Result<Vec<FindEntry>, String> {
    let root = match &options.root {
        Some(path) => ctx
            .policy
            .resolve_existing_path(ctx.cwd.as_path(), Some(path))?,
        None => ctx.cwd.clone(),
    };
    let name_glob = options
        .name_glob
        .as_ref()
        .map(|pattern| compile_single_glob(pattern))
        .transpose()?;
    let name_matcher = name_glob.as_ref().map(Glob::compile_matcher);

    let mut builder = WalkBuilder::new(&root);
    builder.hidden(false);
    builder.git_ignore(true);
    builder.git_exclude(true);
    builder.git_global(true);
    builder.ignore(true);
    if let Some(depth) = options.max_depth {
        builder.max_depth(Some(depth));
    }

    let mut entries = Vec::new();
    for entry in builder.build() {
        let entry = entry.map_err(|error| format!("find walk failed: {error}"))?;
        let path = entry.path();
        if path == root {
            continue;
        }

        let metadata = entry
            .metadata()
            .map_err(|error| format!("failed to inspect '{}': {error}", display_path(path)))?;
        let is_dir = metadata.is_dir();
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();

        if let Some(glob) = &name_matcher {
            if !glob.is_match(&file_name) {
                continue;
            }
        }

        if let Some(entry_type) = &options.entry_type {
            match entry_type.as_str() {
                "f" if is_dir => continue,
                "d" if !is_dir => continue,
                _ => {}
            }
        }

        if let Some(ext) = &options.ext {
            let current_ext = path
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or("");
            if current_ext != ext {
                continue;
            }
        }

        let size = metadata.is_file().then_some(metadata.len());
        if let Some(filter) = &options.size_filter {
            let current_size = size.unwrap_or(0);
            if !filter.matches(current_size) {
                continue;
            }
        }

        entries.push(FindEntry {
            path: ctx.display_path(path),
            entry_type: if is_dir { "dir" } else { "file" },
            size,
        });
    }

    entries.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(entries)
}

fn render_find_output(mode: OutputMode, entries: &[FindEntry]) -> Output {
    match mode {
        OutputMode::Text => {
            let rendered = if entries.is_empty() {
                String::new()
            } else {
                format!(
                    "{}\n",
                    entries
                        .iter()
                        .map(|entry| entry.path.clone())
                        .collect::<Vec<_>>()
                        .join("\n")
                )
            };
            Output::text(rendered)
        }
        OutputMode::Json | OutputMode::Xml => Output::Value(OutputValue::from({
            let mut root = OutputRecord::new();
            root.insert(
                "entries".to_string(),
                OutputValue::from(
                    entries
                        .iter()
                        .map(|entry| {
                            let mut record = OutputRecord::new();
                            record
                                .insert("path".to_string(), OutputValue::from(entry.path.as_str()));
                            record.insert("type".to_string(), OutputValue::from(entry.entry_type));
                            record.insert(
                                "size".to_string(),
                                match entry.size {
                                    Some(size) => OutputValue::Integer(
                                        i64::try_from(size).unwrap_or(i64::MAX),
                                    ),
                                    None => OutputValue::Null,
                                },
                            );
                            OutputValue::from(record)
                        })
                        .collect::<Vec<_>>(),
                ),
            );
            root
        })),
    }
}

fn build_tree(ctx: &CommandContext<'_>, options: &TreeOptions) -> Result<TreeNode, String> {
    let root_path = match &options.root {
        Some(path) => ctx
            .policy
            .resolve_existing_path(ctx.cwd.as_path(), Some(path))?,
        None => ctx.cwd.clone(),
    };
    let ignore_glob = options
        .ignore_glob
        .as_ref()
        .map(|pattern| compile_single_glob(pattern))
        .transpose()?;
    let metadata = fs::metadata(&root_path)
        .map_err(|error| format!("failed to inspect '{}': {error}", display_path(&root_path)))?;
    let root_name = if root_path.as_path() == ctx.cwd.as_path() {
        ".".to_string()
    } else {
        root_path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or(".")
            .to_string()
    };
    let mut root = TreeNode {
        name: root_name,
        entry_type: if metadata.is_dir() { "dir" } else { "file" },
        size: metadata.is_file().then_some(metadata.len()),
        children: Vec::new(),
    };

    if root.entry_type != "dir" {
        return Ok(root);
    }

    let mut builder = WalkBuilder::new(&root_path);
    builder.hidden(false);
    builder.git_ignore(true);
    builder.git_exclude(true);
    builder.git_global(true);
    builder.ignore(true);
    builder.max_depth(Some(options.depth));

    let ignore_matcher = ignore_glob.as_ref().map(Glob::compile_matcher);

    for entry in builder.build() {
        let entry = entry.map_err(|error| format!("tree walk failed: {error}"))?;
        let path = entry.path();
        if path == root_path {
            continue;
        }

        let file_type = entry.file_type();
        let is_dir = file_type.map(|kind| kind.is_dir()).unwrap_or(false);
        if options.dirs_only && !is_dir {
            continue;
        }

        let relative = path.strip_prefix(&root_path).unwrap_or(path);
        let relative_text = relative.to_string_lossy().replace('\\', "/");
        if ignore_matcher
            .as_ref()
            .map(|matcher| matcher.is_match(relative_text.as_str()))
            .unwrap_or(false)
        {
            continue;
        }

        let metadata = entry
            .metadata()
            .map_err(|error| format!("failed to inspect '{}': {error}", display_path(path)))?;
        let components = relative
            .components()
            .filter_map(|component| component.as_os_str().to_str())
            .map(ToOwned::to_owned)
            .collect::<Vec<_>>();

        insert_tree_path(
            &mut root,
            &components,
            is_dir,
            metadata.is_file().then_some(metadata.len()),
        );
    }

    sort_tree_children(&mut root);
    Ok(root)
}

fn render_tree_output(mode: OutputMode, root: &TreeNode, show_size: bool) -> Output {
    match mode {
        OutputMode::Text => Output::text(render_tree_text(root, show_size)),
        OutputMode::Json | OutputMode::Xml => Output::Value(tree_node_value(root, show_size)),
    }
}

fn insert_tree_path(node: &mut TreeNode, components: &[String], is_dir: bool, size: Option<u64>) {
    if components.is_empty() {
        return;
    }

    let name = &components[0];
    if components.len() == 1 {
        node.children.push(TreeNode {
            name: name.clone(),
            entry_type: if is_dir { "dir" } else { "file" },
            size,
            children: Vec::new(),
        });
        return;
    }

    let index = node
        .children
        .iter()
        .position(|child| child.name == *name && child.entry_type == "dir")
        .unwrap_or_else(|| {
            node.children.push(TreeNode {
                name: name.clone(),
                entry_type: "dir",
                size: None,
                children: Vec::new(),
            });
            node.children.len() - 1
        });

    insert_tree_path(&mut node.children[index], &components[1..], is_dir, size);
}

fn sort_tree_children(node: &mut TreeNode) {
    node.children.sort_by(|left, right| {
        (left.entry_type != "dir", left.name.to_ascii_lowercase())
            .cmp(&(right.entry_type != "dir", right.name.to_ascii_lowercase()))
    });
    for child in &mut node.children {
        sort_tree_children(child);
    }
}

fn render_tree_text(root: &TreeNode, show_size: bool) -> String {
    let mut lines = vec![tree_text_label(root, show_size)];
    render_tree_text_children(root, "", &mut lines, show_size);
    format!("{}\n", lines.join("\n"))
}

fn render_tree_text_children(
    node: &TreeNode,
    prefix: &str,
    lines: &mut Vec<String>,
    show_size: bool,
) {
    let total = node.children.len();
    for (index, child) in node.children.iter().enumerate() {
        let is_last = index + 1 == total;
        let branch = if is_last { "└── " } else { "├── " };
        lines.push(format!(
            "{prefix}{branch}{}",
            tree_text_label(child, show_size)
        ));
        if child.entry_type == "dir" && !child.children.is_empty() {
            let next_prefix = if is_last {
                format!("{prefix}    ")
            } else {
                format!("{prefix}│   ")
            };
            render_tree_text_children(child, &next_prefix, lines, show_size);
        }
    }
}

fn tree_text_label(node: &TreeNode, show_size: bool) -> String {
    let mut label = if node.entry_type == "dir" && node.name != "." {
        format!("{}/", node.name)
    } else {
        node.name.clone()
    };
    if show_size && node.entry_type == "file" {
        if let Some(size) = node.size {
            label.push_str(&format!(" ({size})"));
        }
    }
    label
}

fn tree_node_value(node: &TreeNode, show_size: bool) -> OutputValue {
    let mut record = OutputRecord::new();
    record.insert("name".to_string(), OutputValue::from(node.name.as_str()));
    record.insert("type".to_string(), OutputValue::from(node.entry_type));
    if show_size {
        record.insert(
            "size".to_string(),
            match node.size {
                Some(size) => OutputValue::Integer(i64::try_from(size).unwrap_or(i64::MAX)),
                None => OutputValue::Null,
            },
        );
    }
    if node.entry_type == "dir" {
        record.insert(
            "children".to_string(),
            OutputValue::from(
                node.children
                    .iter()
                    .map(|child| tree_node_value(child, show_size))
                    .collect::<Vec<_>>(),
            ),
        );
    }
    OutputValue::from(record)
}

fn compile_single_glob(pattern: &str) -> Result<Glob, String> {
    Glob::new(pattern).map_err(|error| format!("invalid glob '{pattern}': {error}"))
}

fn parse_size_filter(raw: &str) -> Result<SizeFilter, String> {
    let (comparison, rest) = if let Some(value) = raw.strip_prefix('+') {
        (SizeComparison::GreaterThan, value)
    } else if let Some(value) = raw.strip_prefix('-') {
        (SizeComparison::LessThan, value)
    } else {
        (SizeComparison::Equal, raw)
    };

    let bytes = parse_size_bytes(rest)?;
    Ok(SizeFilter { comparison, bytes })
}

fn parse_size_bytes(raw: &str) -> Result<u64, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("size filter cannot be empty".to_string());
    }

    let (digits, multiplier) = match raw.chars().last().expect("raw is not empty") {
        'K' | 'k' => (&raw[..raw.len() - 1], 1024_u64),
        'M' | 'm' => (&raw[..raw.len() - 1], 1024_u64 * 1024),
        'G' | 'g' => (&raw[..raw.len() - 1], 1024_u64 * 1024 * 1024),
        _ => (raw, 1_u64),
    };

    let value = digits
        .parse::<u64>()
        .map_err(|_| format!("invalid size value '{raw}'"))?;
    Ok(value.saturating_mul(multiplier))
}

impl SizeFilter {
    fn matches(&self, size: u64) -> bool {
        match self.comparison {
            SizeComparison::GreaterThan => size > self.bytes,
            SizeComparison::LessThan => size < self.bytes,
            SizeComparison::Equal => size == self.bytes,
        }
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
    policy: &'a CapabilityPolicy,
    cwd: &'a Path,
    files: HashMap<PathBuf, WorkingFile>,
}

impl<'a> WorkingTree<'a> {
    fn new(policy: &'a CapabilityPolicy, cwd: &'a Path) -> Result<Self, String> {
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
                    .resolve_path(self.cwd, Some(edit.path.as_str()))?;
                let content = edit.content.clone().unwrap_or_default();
                self.ensure_loaded(&path)?;
                let file = self.files.get_mut(&path).expect("file should be loaded");
                file.current = UndoEntry::Text(content);
            }
            "insert" => {
                let path = self
                    .policy
                    .resolve_path(self.cwd, Some(edit.path.as_str()))?;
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
                    .resolve_path(self.cwd, Some(edit.path.as_str()))?;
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
                    .resolve_path(self.cwd, Some(edit.path.as_str()))?;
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
                    .resolve_path(self.cwd, Some(edit.path.as_str()))?;
                self.ensure_loaded(&path)?;
                let file = self.files.get_mut(&path).expect("file should be loaded");
                file.current = UndoEntry::Missing;
            }
            _ => return Err(format!("unsupported edit action '{action}'")),
        }

        let display_path = self.display_path_for(edit.path.as_str())?;
        Ok(BatchEditResult {
            path: display_path,
            action: action.to_string(),
        })
    }

    fn commit(self, edit_state: &mut EditState) -> Result<(), String> {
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
            Err(_) => display_path(path),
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
    use super::{BuiltinOutcome, execute, execute_with_stdin};
    use crate::{
        command::CommandOutcome,
        edit_state::EditState,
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

    fn execute_once(
        command: &ParsedCommand,
        cwd: &mut PathBuf,
        policy: &crate::capability::CapabilityPolicy,
        output_mode: OutputMode,
    ) -> Result<BuiltinOutcome, String> {
        execute(command, cwd, policy, output_mode, &mut EditState::new())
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

        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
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

        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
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

        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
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

        let error = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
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

        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("write should succeed");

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

        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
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

        let error = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect_err("stdin and inline content should conflict");
        assert!(error.contains("mutually exclusive"));
    }

    #[test]
    fn grep_finds_matches_in_text_mode() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("search.txt"), "alpha\nbeta\nalphabet\n")
            .expect("search fixture should be written");

        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "grep".to_string(),
            args: vec!["alpha".to_string(), "search.txt".to_string()],
        };

        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("grep should succeed");

        match outcome {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => {
                assert!(text.contains("/search.txt:1:alpha"));
                assert!(text.contains("/search.txt:3:alphabet"));
            }
            _ => panic!("grep should return text output"),
        }
    }

    #[test]
    fn rg_alias_uses_the_same_search_implementation() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("alias.txt"), "todo\nDONE\n")
            .expect("alias fixture should be written");

        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "rg".to_string(),
            args: vec![
                "done".to_string(),
                "alias.txt".to_string(),
                "--ignore-case".to_string(),
            ],
        };

        let outcome =
            execute_once(&command, &mut cwd, &policy, OutputMode::Text).expect("rg should succeed");

        match outcome {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => assert!(text.contains("/alias.txt:2:DONE")),
            _ => panic!("rg should reuse grep text output"),
        }
    }

    #[test]
    fn grep_emits_structured_matches_in_json_mode() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("json-search.txt"), "alpha\nbeta\nalphabet\n")
            .expect("json fixture should be written");

        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "grep".to_string(),
            args: vec![
                "alpha".to_string(),
                "json-search.txt".to_string(),
                "--json".to_string(),
            ],
        };

        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("grep should succeed");

        match outcome {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(value)),
                output_mode,
            } => {
                assert_eq!(output_mode, OutputMode::Json);
                let rendered = Output::Value(value)
                    .render(OutputMode::Json)
                    .expect("grep value should render")
                    .expect("grep value should produce json");
                assert!(rendered.contains("\"matches\""));
                assert!(rendered.contains("\"path\": \"/json-search.txt\""));
                assert!(rendered.contains("\"line\": 1"));
            }
            _ => panic!("grep should produce structured json output"),
        }
    }

    #[test]
    fn grep_supports_files_only_and_count_modes() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("one.txt"), "todo\n").expect("first fixture should be written");
        fs::write(dirs.root.join("two.txt"), "nothing here\n")
            .expect("second fixture should be written");

        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);

        let files_only = ParsedCommand {
            program: "grep".to_string(),
            args: vec![
                "todo".to_string(),
                ".".to_string(),
                "--files-only".to_string(),
                "--sort".to_string(),
                "path".to_string(),
            ],
        };
        let count = ParsedCommand {
            program: "grep".to_string(),
            args: vec![
                "todo".to_string(),
                ".".to_string(),
                "--count".to_string(),
                "--sort".to_string(),
                "path".to_string(),
            ],
        };

        let files_only_out = execute_once(&files_only, &mut cwd, &policy, OutputMode::Text)
            .expect("files-only grep should succeed");
        let count_out = execute_once(&count, &mut cwd, &policy, OutputMode::Text)
            .expect("count grep should succeed");

        match files_only_out {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => assert!(text.contains("/one.txt")),
            _ => panic!("files-only grep should return text output"),
        }

        match count_out {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => assert!(text.contains("/one.txt:1")),
            _ => panic!("count grep should return text output"),
        }
    }

    #[test]
    fn find_filters_by_name_type_and_extension() {
        let dirs = TestDirs::new();
        fs::create_dir_all(dirs.root.join("src")).expect("src dir should be created");
        fs::create_dir_all(dirs.root.join("doc")).expect("doc dir should be created");
        fs::write(dirs.root.join("src").join("main.rs"), "fn main() {}\n")
            .expect("rust file should be written");
        fs::write(dirs.root.join("doc").join("plan.md"), "# plan\n")
            .expect("doc file should be written");

        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "find".to_string(),
            args: vec![
                ".".to_string(),
                "--type".to_string(),
                "f".to_string(),
                "--ext".to_string(),
                "rs".to_string(),
                "--name".to_string(),
                "*.rs".to_string(),
            ],
        };

        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("find should succeed");

        match outcome {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => {
                assert!(text.contains("/src/main.rs"));
                assert!(!text.contains("/doc/plan.md"));
            }
            _ => panic!("find should return text output"),
        }
    }

    #[test]
    fn find_emits_structured_entries_in_json_mode() {
        let dirs = TestDirs::new();
        fs::create_dir_all(dirs.root.join("src")).expect("src dir should be created");
        fs::write(dirs.root.join("src").join("main.rs"), "fn main() {}\n")
            .expect("rust file should be written");

        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "find".to_string(),
            args: vec![".".to_string(), "--json".to_string()],
        };

        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("find should succeed");

        match outcome {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(value)),
                output_mode,
            } => {
                assert_eq!(output_mode, OutputMode::Json);
                let rendered = Output::Value(value)
                    .render(OutputMode::Json)
                    .expect("find value should render")
                    .expect("find value should produce json");
                assert!(rendered.contains("\"entries\""));
                assert!(rendered.contains("\"path\": \"/src/main.rs\""));
            }
            _ => panic!("find should produce structured json output"),
        }
    }

    #[test]
    fn tree_renders_directory_structure_in_text_mode() {
        let dirs = TestDirs::new();
        fs::create_dir_all(dirs.root.join("src").join("nested"))
            .expect("nested dir should be created");
        fs::write(dirs.root.join("src").join("main.rs"), "fn main() {}\n")
            .expect("main file should be written");
        fs::write(
            dirs.root.join("src").join("nested").join("lib.rs"),
            "pub fn lib() {}\n",
        )
        .expect("nested file should be written");

        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "tree".to_string(),
            args: vec!["src".to_string(), "-L".to_string(), "2".to_string()],
        };

        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("tree should succeed");

        match outcome {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => {
                assert!(text.contains("src/"));
                assert!(text.contains("main.rs"));
                assert!(text.contains("nested/"));
            }
            _ => panic!("tree should return text output"),
        }
    }

    #[test]
    fn tree_emits_nested_structure_in_json_mode() {
        let dirs = TestDirs::new();
        fs::create_dir_all(dirs.root.join("src")).expect("src dir should be created");
        fs::write(dirs.root.join("src").join("main.rs"), "fn main() {}\n")
            .expect("main file should be written");

        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "tree".to_string(),
            args: vec!["src".to_string(), "--json".to_string()],
        };

        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("tree should succeed");

        match outcome {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(value)),
                output_mode,
            } => {
                assert_eq!(output_mode, OutputMode::Json);
                let rendered = Output::Value(value)
                    .render(OutputMode::Json)
                    .expect("tree value should render")
                    .expect("tree value should produce json");
                assert!(rendered.contains("\"name\": \"src\""));
                assert!(rendered.contains("\"children\""));
                assert!(rendered.contains("\"main.rs\""));
            }
            _ => panic!("tree should produce structured json output"),
        }
    }

    #[test]
    fn outline_reports_top_level_rust_symbols() {
        let dirs = TestDirs::new();
        fs::write(
            dirs.root.join("outline.rs"),
            "struct Parser {}\n\nfn parse() {}\nconst VALUE: i32 = 1;\n",
        )
        .expect("outline fixture should be written");

        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "outline".to_string(),
            args: vec!["outline.rs".to_string()],
        };

        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("outline should succeed");

        match outcome {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => {
                assert!(text.contains("/outline.rs"));
                assert!(text.contains("struct    Parser"));
                assert!(text.contains("function  parse"));
                assert!(text.contains("const     VALUE"));
            }
            _ => panic!("outline should return text output"),
        }
    }

    #[test]
    fn outline_supports_kind_filtering_in_json_mode() {
        let dirs = TestDirs::new();
        fs::write(
            dirs.root.join("outline.ts"),
            "class Service {}\nconst answer = 42;\nfunction main() {}\n",
        )
        .expect("outline fixture should be written");

        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "outline".to_string(),
            args: vec![
                "outline.ts".to_string(),
                "--kinds".to_string(),
                "class,function".to_string(),
                "--json".to_string(),
            ],
        };

        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("outline should succeed");

        match outcome {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(value)),
                output_mode,
            } => {
                assert_eq!(output_mode, OutputMode::Json);
                let rendered = Output::Value(value)
                    .render(OutputMode::Json)
                    .expect("outline value should render")
                    .expect("outline value should produce json");
                assert!(rendered.contains("\"Service\""));
                assert!(rendered.contains("\"main\""));
                assert!(!rendered.contains("\"answer\""));
            }
            _ => panic!("outline should produce structured json output"),
        }
    }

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
            BuiltinOutcome::Executed {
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
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => assert!(text.contains("/old.txt -> /new.txt: 1 insertion, 1 deletion")),
            _ => panic!("diff --stat should return text output"),
        }

        match json_out {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(value)),
                output_mode,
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

    #[test]
    fn undo_restores_the_previous_file_contents() {
        let dirs = TestDirs::new();
        let file = dirs.root.join("undo.txt");
        fs::write(&file, "a\nb\nc\n").expect("fixture should be written");

        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut edit_state = EditState::new();
        let mut cwd = canonical(&dirs.root);

        execute_with_stdin(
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

        execute_with_stdin(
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

        execute_with_stdin(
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

        execute_with_stdin(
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

        let error = execute_with_stdin(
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
