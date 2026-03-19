use crate::capability::CapabilityPolicy;
use crate::process::ProcessResult;
use globset::Glob;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct Problem {
    pub id: u64,
    pub tool: String,
    pub severity: String,
    pub message: String,
    pub path: Option<String>,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub code: Option<String>,
    pub snippet: Option<String>,
    pub hint: Option<String>,
    pub source_run_id: String,
}

#[derive(Debug, Default)]
pub struct DiagnosticsStore {
    next_id: u64,
    items: Vec<Problem>,
}

impl DiagnosticsStore {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            items: Vec::new(),
        }
    }

    pub fn items(&self) -> &[Problem] {
        &self.items
    }

    pub fn add_problem(&mut self, mut problem: Problem) {
        if problem.id == 0 {
            problem.id = self.next_id;
            self.next_id += 1;
        }
        self.items.push(problem);
    }

    pub fn clear(&mut self, tool: Option<&str>) {
        match tool {
            Some(tool) => self
                .items
                .retain(|problem| !problem.tool.eq_ignore_ascii_case(tool)),
            None => self.items.clear(),
        }
    }

    pub fn ingest_process_result(
        &mut self,
        policy: &CapabilityPolicy,
        run_id: &str,
        result: &ProcessResult,
    ) -> usize {
        let problems = parse_process_problems(policy, run_id, result);
        let count = problems.len();
        for problem in problems {
            self.add_problem(problem);
        }
        count
    }

    pub fn filtered_items(
        &self,
        path: Option<&str>,
        tool: Option<&str>,
        severity: Option<&str>,
        limit: Option<usize>,
    ) -> Result<Vec<&Problem>, String> {
        let matcher = path
            .map(|pattern| Glob::new(pattern).map(|glob| glob.compile_matcher()))
            .transpose()
            .map_err(|error| format!("invalid path glob '{path:?}': {error}"))?;

        let mut items = self
            .items
            .iter()
            .filter(|problem| {
                tool.is_none_or(|value| problem.tool.eq_ignore_ascii_case(value))
                    && severity.is_none_or(|value| problem.severity.eq_ignore_ascii_case(value))
                    && matcher.as_ref().is_none_or(|glob| {
                        problem.path.as_deref().is_some_and(|path| {
                            glob.is_match(Path::new(path.trim_start_matches('/')))
                        })
                    })
            })
            .collect::<Vec<_>>();

        if let Some(limit) = limit {
            items.truncate(limit);
        }
        Ok(items)
    }
}

fn parse_process_problems(
    policy: &CapabilityPolicy,
    run_id: &str,
    result: &ProcessResult,
) -> Vec<Problem> {
    let tool = detect_tool(result);
    let mut problems = match tool.as_str() {
        "cargo" | "rustc" | "clippy" => parse_rust_like_problems(policy, run_id, &tool, result),
        "cargo test" => parse_cargo_test_problems(run_id, result),
        _ => Vec::new(),
    };

    if problems.is_empty() && result.exit_code != 0 {
        problems.push(Problem {
            id: 0,
            tool,
            severity: "error".to_string(),
            message: format!("{} exited with status {}", result.program, result.exit_code),
            path: None,
            line: None,
            column: None,
            code: None,
            snippet: result.stderr.lines().next().map(ToOwned::to_owned),
            hint: None,
            source_run_id: run_id.to_string(),
        });
    }

    problems
}

fn detect_tool(result: &ProcessResult) -> String {
    let program = result.program.to_ascii_lowercase();
    if program.contains("cargo") {
        match result.args.first().map(String::as_str) {
            Some("clippy") => "clippy".to_string(),
            Some("test") => "cargo test".to_string(),
            Some("check") => "cargo".to_string(),
            _ => "cargo".to_string(),
        }
    } else if program.contains("rustc") {
        "rustc".to_string()
    } else {
        result.program.clone()
    }
}

fn parse_rust_like_problems(
    policy: &CapabilityPolicy,
    run_id: &str,
    tool: &str,
    result: &ProcessResult,
) -> Vec<Problem> {
    let text = if result.stderr.is_empty() {
        result.stdout.as_str()
    } else {
        result.stderr.as_str()
    };
    let lines = text.lines().collect::<Vec<_>>();
    let mut problems = Vec::new();
    let mut index = 0usize;

    while index < lines.len() {
        let line = lines[index].trim();
        let severity = if line.starts_with("error") {
            Some("error")
        } else if line.starts_with("warning") {
            Some("warning")
        } else {
            None
        };

        if let Some(severity) = severity {
            let (message, code) = parse_message_and_code(line);
            let mut path = None;
            let mut line_no = None;
            let mut column = None;
            let mut snippet = None;
            let mut hint = None;

            for lookahead in lines.iter().skip(index + 1).take(8) {
                let trimmed = lookahead.trim();
                if let Some((file, line_value, column_value)) = parse_rust_location(trimmed) {
                    path = relativize_path(policy, &file);
                    line_no = Some(line_value);
                    column = Some(column_value);
                } else if trimmed.starts_with("help:") && hint.is_none() {
                    hint = Some(trimmed.trim_start_matches("help:").trim().to_string());
                } else if trimmed.contains('|') && snippet.is_none() {
                    let value = trimmed.split('|').nth(1).map(str::trim).unwrap_or("");
                    if !value.is_empty() {
                        snippet = Some(value.to_string());
                    }
                }
            }

            problems.push(Problem {
                id: 0,
                tool: tool.to_string(),
                severity: severity.to_string(),
                message,
                path,
                line: line_no,
                column,
                code,
                snippet,
                hint,
                source_run_id: run_id.to_string(),
            });
        }

        index += 1;
    }

    problems
}

fn parse_cargo_test_problems(run_id: &str, result: &ProcessResult) -> Vec<Problem> {
    let mut problems = Vec::new();
    for line in result.stdout.lines().chain(result.stderr.lines()) {
        let trimmed = line.trim();
        if trimmed.ends_with("FAILED") || trimmed.contains("test result: FAILED") {
            problems.push(Problem {
                id: 0,
                tool: "cargo test".to_string(),
                severity: "error".to_string(),
                message: trimmed.to_string(),
                path: None,
                line: None,
                column: None,
                code: None,
                snippet: None,
                hint: None,
                source_run_id: run_id.to_string(),
            });
        }
    }
    problems
}

fn parse_message_and_code(line: &str) -> (String, Option<String>) {
    if let Some(rest) = line.strip_prefix("error[") {
        if let Some((code, message)) = rest.split_once("]:") {
            return (message.trim().to_string(), Some(code.to_string()));
        }
    }
    if let Some(rest) = line.strip_prefix("warning[") {
        if let Some((code, message)) = rest.split_once("]:") {
            return (message.trim().to_string(), Some(code.to_string()));
        }
    }
    if let Some((_, message)) = line.split_once(':') {
        (message.trim().to_string(), None)
    } else {
        (line.to_string(), None)
    }
}

fn parse_rust_location(line: &str) -> Option<(String, usize, usize)> {
    let location = line.strip_prefix("-->")?.trim();
    let mut parts = location.rsplitn(3, ':');
    let column = parts.next()?.parse().ok()?;
    let line_no = parts.next()?.parse().ok()?;
    let path = parts.next()?.to_string();
    Some((path, line_no, column))
}

fn relativize_path(policy: &CapabilityPolicy, file: &str) -> Option<String> {
    let path = Path::new(file);
    if path.is_absolute() {
        return path
            .strip_prefix(policy.workspace_root())
            .ok()
            .map(|relative| format!("/{}", relative.to_string_lossy().replace('\\', "/")));
    }
    Some(format!("/{}", file.replace('\\', "/")))
}

#[cfg(test)]
mod tests {
    use super::{DiagnosticsStore, detect_tool};
    use crate::{capability::CapabilityPolicy, process::ProcessResult};
    use std::path::PathBuf;

    #[test]
    fn detects_rust_tools() {
        let result = ProcessResult {
            program: "cargo".to_string(),
            args: vec!["clippy".to_string()],
            exit_code: 1,
            stdout: String::new(),
            stderr: String::new(),
            duration_ms: 1,
            timed_out: false,
            killed: false,
            status_label: "fail".to_string(),
        };
        assert_eq!(detect_tool(&result), "clippy");
    }

    #[test]
    fn ingests_rust_diagnostics() {
        let policy = CapabilityPolicy::from_env(PathBuf::from("C:/tmp"));
        let mut store = DiagnosticsStore::new();
        let result = ProcessResult {
            program: "cargo".to_string(),
            args: vec!["check".to_string()],
            exit_code: 101,
            stdout: String::new(),
            stderr: "error[E0425]: cannot find value `x` in this scope\n --> src/main.rs:3:5\n  |\n3 |     x\n  |     ^ not found in this scope\nhelp: consider importing it\n".to_string(),
            duration_ms: 1,
            timed_out: false,
            killed: false,
            status_label: "fail".to_string(),
        };
        let count = store.ingest_process_result(&policy, "run-1", &result);
        assert_eq!(count, 1);
        assert_eq!(store.items()[0].severity, "error");
        assert_eq!(store.items()[0].line, Some(3));
    }
}
