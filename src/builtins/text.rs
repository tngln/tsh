use crate::{
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    output::{Output, OutputRecord, OutputValue},
    text_io,
    typed_args::ArgType,
};
use regex::RegexBuilder;
use serde_json::Value;
use std::cmp::Ordering;

pub(crate) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(SortCommand))?;
    registry.register(Box::new(UniqCommand))?;
    registry.register(Box::new(WhereCommand))?;
    Ok(())
}

struct SortCommand;
struct UniqCommand;
struct WhereCommand;

impl Command for SortCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("sort", "sort text lines from a file or stdin")
            .with_positionals(vec![PositionalArg::optional(
                "path",
                ArgType::Path,
                "input file; omit to read from stdin",
            )])
            .with_flags(vec![
                FlagArg::switch("reverse", Some('r'), "reverse the output order"),
                FlagArg::switch("numeric", Some('n'), "sort by numeric key"),
                FlagArg::value("key", Some('k'), ArgType::Int, "1-indexed whitespace field"),
                FlagArg::switch("unique", Some('u'), "deduplicate after sorting"),
                FlagArg::value(
                    "limit",
                    None,
                    ArgType::Int,
                    "maximum number of lines to emit",
                ),
            ])
            .with_examples(vec![
                "sort Cargo.toml",
                "cat words.txt | sort -u",
                "cat nums.txt | sort -n -k 1",
            ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let mut lines = read_text_lines(ctx, "path")?;
        let key = match ctx.args.int("key") {
            Some(value) => parse_positive_int(value, "key")?,
            None => 1,
        };
        let numeric = ctx.args.flag_enabled("numeric");
        let reverse = ctx.args.flag_enabled("reverse");

        lines.sort_by(|left, right| compare_sort_lines(left, right, key, numeric));
        if reverse {
            lines.reverse();
        }
        if ctx.args.flag_enabled("unique") {
            lines.dedup();
        }

        let (lines, truncated) = apply_line_limit(lines, ctx.args.int("limit"), "limit")?;
        Ok(CommandOutcome::Continue(render_line_collection(
            ctx.output_mode,
            "lines",
            lines,
            truncated,
        )))
    }
}

impl Command for UniqCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("uniq", "remove adjacent duplicate lines")
            .with_positionals(vec![PositionalArg::optional(
                "path",
                ArgType::Path,
                "input file; omit to read from stdin",
            )])
            .with_flags(vec![
                FlagArg::switch(
                    "count",
                    Some('c'),
                    "prefix each emitted line with its count",
                ),
                FlagArg::switch("repeated", Some('d'), "only emit duplicate groups"),
                FlagArg::switch("ignore-case", Some('i'), "compare lines case-insensitively"),
                FlagArg::value(
                    "limit",
                    None,
                    ArgType::Int,
                    "maximum number of lines to emit",
                ),
            ])
            .with_examples(vec![
                "uniq names.txt",
                "cat names.txt | uniq -c",
                "sort names.txt | uniq -d",
            ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let lines = read_text_lines(ctx, "path")?;
        let ignore_case = ctx.args.flag_enabled("ignore-case");
        let with_count = ctx.args.flag_enabled("count");
        let repeated_only = ctx.args.flag_enabled("repeated");

        let mut output = Vec::new();
        for group in group_adjacent_lines(lines, ignore_case) {
            if repeated_only && group.count < 2 {
                continue;
            }
            if with_count {
                output.push(format!("{} {}", group.count, group.value));
            } else {
                output.push(group.value);
            }
        }

        let (lines, truncated) = apply_line_limit(output, ctx.args.int("limit"), "limit")?;
        Ok(CommandOutcome::Continue(render_line_collection(
            ctx.output_mode,
            "lines",
            lines,
            truncated,
        )))
    }
}

impl Command for WhereCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new(
            "where",
            "filter stdin text or structured items with fixed predicates",
        )
        .with_flags(vec![
            FlagArg::value(
                "contains",
                None,
                ArgType::String,
                "keep lines containing a substring",
            ),
            FlagArg::value(
                "regex",
                None,
                ArgType::String,
                "keep lines matching a regex",
            ),
            FlagArg::value(
                "field",
                None,
                ArgType::String,
                "field name for structured filtering",
            ),
            FlagArg::value(
                "eq",
                None,
                ArgType::String,
                "keep items whose field equals this value",
            ),
            FlagArg::value(
                "ne",
                None,
                ArgType::String,
                "keep items whose field does not equal this value",
            ),
            FlagArg::switch("ignore-case", None, "case-insensitive text comparisons"),
            FlagArg::value(
                "limit",
                None,
                ArgType::Int,
                "maximum number of lines to emit",
            ),
        ])
        .with_examples(vec![
            "grep \"TODO\" src | where --contains main",
            "history --json | where --field exit_code --eq 0",
        ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let stdin = ctx
            .stdin
            .ok_or_else(|| "where requires stdin input".to_string())?;
        let field = ctx.args.string("field");
        let eq = ctx.args.string("eq");
        let ne = ctx.args.string("ne");

        if (eq.is_some() || ne.is_some()) && field.is_none() {
            return Err("where --eq/--ne requires --field".to_string());
        }
        if eq.is_some() && ne.is_some() {
            return Err("where --eq and --ne are mutually exclusive".to_string());
        }

        if field.is_some() {
            let items = filter_structured_items(stdin, field.unwrap_or_default(), eq, ne)?;
            let (items, truncated) = apply_value_limit(items, ctx.args.int("limit"), "limit")?;
            return Ok(CommandOutcome::Continue(render_structured_collection(
                ctx.output_mode,
                items,
                truncated,
            )));
        }

        let mut lines = stdin.lines().map(ToOwned::to_owned).collect::<Vec<_>>();
        if let Some(pattern) = ctx.args.string("contains") {
            let ignore_case = ctx.args.flag_enabled("ignore-case");
            lines.retain(|line| contains_pattern(line, pattern, ignore_case));
        }
        if let Some(pattern) = ctx.args.string("regex") {
            let regex = RegexBuilder::new(pattern)
                .case_insensitive(ctx.args.flag_enabled("ignore-case"))
                .build()
                .map_err(|error| format!("invalid regex '{pattern}': {error}"))?;
            lines.retain(|line| regex.is_match(line));
        }

        let (lines, truncated) = apply_line_limit(lines, ctx.args.int("limit"), "limit")?;
        Ok(CommandOutcome::Continue(render_line_collection(
            ctx.output_mode,
            "items",
            lines,
            truncated,
        )))
    }
}

fn read_text_lines(ctx: &CommandContext<'_>, path_name: &str) -> Result<Vec<String>, String> {
    let content = match ctx.args.string(path_name) {
        Some(target) => {
            let path = ctx
                .policy
                .resolve_existing_path(ctx.cwd.as_path(), Some(target))?;
            let display_path = ctx.display_path(&path);
            text_io::read_text_file(&path, &display_path)?
        }
        None => ctx
            .stdin
            .ok_or_else(|| format!("{path_name} is required unless stdin is provided"))?
            .to_string(),
    };
    Ok(split_preserving_empty_lines(&content))
}

fn split_preserving_empty_lines(content: &str) -> Vec<String> {
    if content.is_empty() {
        return Vec::new();
    }
    let mut lines = content
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).to_string())
        .collect::<Vec<_>>();
    if content.ends_with('\n') {
        let _ = lines.pop();
    }
    lines
}

fn parse_positive_int(value: i64, field_name: &str) -> Result<usize, String> {
    if value <= 0 {
        return Err(format!("{field_name} must be a positive integer"));
    }
    usize::try_from(value).map_err(|_| format!("{field_name} is too large"))
}

fn parse_non_negative_int(value: i64, field_name: &str) -> Result<usize, String> {
    if value < 0 {
        return Err(format!("{field_name} must be zero or greater"));
    }
    usize::try_from(value).map_err(|_| format!("{field_name} is too large"))
}

fn compare_sort_lines(left: &str, right: &str, key: usize, numeric: bool) -> Ordering {
    let left_key = extract_sort_key(left, key);
    let right_key = extract_sort_key(right, key);
    if numeric {
        let left_num = left_key.parse::<f64>().unwrap_or(f64::MIN);
        let right_num = right_key.parse::<f64>().unwrap_or(f64::MIN);
        left_num
            .partial_cmp(&right_num)
            .unwrap_or(Ordering::Equal)
            .then_with(|| left.cmp(right))
    } else {
        left_key.cmp(&right_key).then_with(|| left.cmp(right))
    }
}

fn extract_sort_key(line: &str, key: usize) -> String {
    line.split_whitespace()
        .nth(key.saturating_sub(1))
        .unwrap_or("")
        .to_string()
}

struct LineGroup {
    value: String,
    count: usize,
}

fn group_adjacent_lines(lines: Vec<String>, ignore_case: bool) -> Vec<LineGroup> {
    let mut groups: Vec<LineGroup> = Vec::new();
    for line in lines {
        match groups.last_mut() {
            Some(group) if lines_equal(&group.value, &line, ignore_case) => {
                group.count += 1;
            }
            _ => groups.push(LineGroup {
                value: line,
                count: 1,
            }),
        }
    }
    groups
}

fn lines_equal(left: &str, right: &str, ignore_case: bool) -> bool {
    if ignore_case {
        left.eq_ignore_ascii_case(right)
    } else {
        left == right
    }
}

fn contains_pattern(line: &str, pattern: &str, ignore_case: bool) -> bool {
    if ignore_case {
        line.to_ascii_lowercase()
            .contains(&pattern.to_ascii_lowercase())
    } else {
        line.contains(pattern)
    }
}

fn apply_line_limit(
    lines: Vec<String>,
    limit: Option<i64>,
    field_name: &str,
) -> Result<(Vec<String>, bool), String> {
    let Some(limit) = limit else {
        return Ok((lines, false));
    };
    let limit = parse_non_negative_int(limit, field_name)?;
    let truncated = lines.len() > limit;
    Ok((lines.into_iter().take(limit).collect(), truncated))
}

fn apply_value_limit(
    items: Vec<Value>,
    limit: Option<i64>,
    field_name: &str,
) -> Result<(Vec<Value>, bool), String> {
    let Some(limit) = limit else {
        return Ok((items, false));
    };
    let limit = parse_non_negative_int(limit, field_name)?;
    let truncated = items.len() > limit;
    Ok((items.into_iter().take(limit).collect(), truncated))
}

fn render_line_collection(
    mode: crate::output::OutputMode,
    field_name: &str,
    lines: Vec<String>,
    truncated: bool,
) -> Output {
    if mode == crate::output::OutputMode::Text {
        return Output::text(format!("{}\n", lines.join("\n")));
    }

    let mut root = OutputRecord::new();
    root.insert(
        field_name.to_string(),
        OutputValue::Array(lines.into_iter().map(OutputValue::from).collect()),
    );
    root.insert("truncated".to_string(), OutputValue::Bool(truncated));
    Output::Value(OutputValue::from(root))
}

fn render_structured_collection(
    mode: crate::output::OutputMode,
    items: Vec<Value>,
    truncated: bool,
) -> Output {
    if mode == crate::output::OutputMode::Text {
        let text = items
            .into_iter()
            .map(|item| serde_json::to_string(&item).unwrap_or_default())
            .collect::<Vec<_>>()
            .join("\n");
        return Output::text(format!("{text}\n"));
    }

    let mut root = OutputRecord::new();
    root.insert(
        "items".to_string(),
        OutputValue::Array(items.into_iter().map(json_to_output_value).collect()),
    );
    root.insert("truncated".to_string(), OutputValue::Bool(truncated));
    Output::Value(OutputValue::from(root))
}

fn filter_structured_items(
    stdin: &str,
    field: &str,
    eq: Option<&str>,
    ne: Option<&str>,
) -> Result<Vec<Value>, String> {
    let parsed: Value = serde_json::from_str(stdin)
        .map_err(|error| format!("where expected JSON stdin: {error}"))?;
    let items = extract_items(&parsed).ok_or_else(|| {
        "where structured mode expects a JSON array or an object containing 'items', 'rows', or 'lines'"
            .to_string()
    })?;

    Ok(items
        .into_iter()
        .filter(|item| matches_structured_item(item, field, eq, ne))
        .cloned()
        .collect())
}

fn extract_items(value: &Value) -> Option<&[Value]> {
    match value {
        Value::Array(items) => Some(items.as_slice()),
        Value::Object(map) => ["items", "rows", "lines"]
            .iter()
            .find_map(|key| map.get(*key))
            .and_then(Value::as_array)
            .map(Vec::as_slice),
        _ => None,
    }
}

fn matches_structured_item(item: &Value, field: &str, eq: Option<&str>, ne: Option<&str>) -> bool {
    let Some(object) = item.as_object() else {
        return false;
    };
    let actual = object.get(field).map(value_as_string).unwrap_or_default();
    match (eq, ne) {
        (Some(expected), None) => actual == expected,
        (None, Some(unexpected)) => actual != unexpected,
        (None, None) => true,
        _ => false,
    }
}

fn value_as_string(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) => value.clone(),
        _ => serde_json::to_string(value).unwrap_or_default(),
    }
}

fn json_to_output_value(value: Value) -> OutputValue {
    match value {
        Value::Null => OutputValue::Null,
        Value::Bool(value) => OutputValue::Bool(value),
        Value::Number(value) => value
            .as_i64()
            .map(OutputValue::Integer)
            .unwrap_or_else(|| OutputValue::String(value.to_string())),
        Value::String(value) => OutputValue::String(value),
        Value::Array(values) => {
            OutputValue::Array(values.into_iter().map(json_to_output_value).collect())
        }
        Value::Object(map) => OutputValue::Object(
            map.into_iter()
                .map(|(key, value)| (key, json_to_output_value(value)))
                .collect(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        audit::AuditLogger,
        builtins::test_support::{TestDirs, canonical, execute_once},
        command::CommandOutcome,
        diagnostics::DiagnosticsStore,
        edit_state::EditState,
        history::HistoryStore,
        job_manager::JobManager,
        output::OutputMode,
        parser::ParsedCommand,
    };
    use std::{collections::HashMap, fs};

    #[test]
    fn sort_supports_numeric_unique_sorting_from_stdin() {
        let dirs = TestDirs::new();
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let mut edit_state = EditState::new();
        let outcome = crate::builtins::execute_with_stdin(
            &ParsedCommand {
                program: "sort".to_string(),
                args: vec!["-n".to_string(), "-u".to_string(), "--json".to_string()],
            },
            &mut cwd,
            &policy,
            OutputMode::Text,
            &mut edit_state,
            &mut HashMap::new(),
            &mut HistoryStore::new(),
            &mut JobManager::new(),
            &mut AuditLogger::new(policy.workspace_root()),
            &mut DiagnosticsStore::new(),
            Some("10\n2\n2\n"),
        )
        .expect("sort should succeed");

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
                assert!(rendered.contains("\"2\""));
                assert!(rendered.contains("\"10\""));
                assert!(rendered.contains("\"truncated\": false"));
            }
            _ => panic!("sort should return structured output"),
        }
    }

    #[test]
    fn uniq_counts_adjacent_duplicates() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("names.txt"), "apple\napple\nbanana\n")
            .expect("fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let outcome = execute_once(
            &ParsedCommand {
                program: "uniq".to_string(),
                args: vec!["names.txt".to_string(), "-c".to_string()],
            },
            &mut cwd,
            &policy,
            OutputMode::Text,
        )
        .expect("uniq should succeed");

        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => {
                assert!(text.contains("2 apple"));
                assert!(text.contains("1 banana"));
            }
            _ => panic!("uniq should return text output"),
        }
    }

    #[test]
    fn where_filters_text_and_structured_input() {
        let dirs = TestDirs::new();
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let mut edit_state = EditState::new();
        let text_out = crate::builtins::execute_with_stdin(
            &ParsedCommand {
                program: "where".to_string(),
                args: vec!["--contains".to_string(), "main".to_string()],
            },
            &mut cwd,
            &policy,
            OutputMode::Text,
            &mut edit_state,
            &mut HashMap::new(),
            &mut HistoryStore::new(),
            &mut JobManager::new(),
            &mut AuditLogger::new(policy.workspace_root()),
            &mut DiagnosticsStore::new(),
            Some("src/main.rs\nsrc/lib.rs\n"),
        )
        .expect("where text should succeed");

        match text_out {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => assert_eq!(text, "src/main.rs\n"),
            _ => panic!("where text should return text output"),
        }

        let structured_out = crate::builtins::execute_with_stdin(
            &ParsedCommand {
                program: "where".to_string(),
                args: vec![
                    "--field".to_string(),
                    "severity".to_string(),
                    "--eq".to_string(),
                    "error".to_string(),
                ],
            },
            &mut cwd,
            &policy,
            OutputMode::Json,
            &mut edit_state,
            &mut HashMap::new(),
            &mut HistoryStore::new(),
            &mut JobManager::new(),
            &mut AuditLogger::new(policy.workspace_root()),
            &mut DiagnosticsStore::new(),
            Some("{\"items\":[{\"severity\":\"error\",\"msg\":\"a\"},{\"severity\":\"warning\",\"msg\":\"b\"}]}"),
        )
        .expect("where structured should succeed");

        match structured_out {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(value)),
                ..
            } => {
                let rendered = Output::Value(value)
                    .render(OutputMode::Json)
                    .expect("json render should succeed")
                    .expect("json output should exist");
                assert!(rendered.contains("\"severity\": \"error\""));
                assert!(!rendered.contains("\"warning\""));
            }
            _ => panic!("where structured should return json output"),
        }
    }
}
