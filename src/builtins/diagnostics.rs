use crate::{
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    diagnostics::Problem,
    output::{Output, OutputRecord, OutputValue},
    typed_args::ArgType,
};
use std::collections::BTreeMap;

pub(crate) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(ProblemsCommand))?;
    Ok(())
}

struct ProblemsCommand;

impl Command for ProblemsCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new(
            "problems",
            "show structured diagnostics extracted from process runs",
        )
        .with_positionals(vec![
            PositionalArg::optional("subcommand", ArgType::String, "list, show, or clear"),
            PositionalArg::optional("value", ArgType::String, "problem id for show"),
        ])
        .with_flags(vec![
            FlagArg::value(
                "path",
                None,
                ArgType::String,
                "filter problems by path glob",
            ),
            FlagArg::value("tool", None, ArgType::String, "filter problems by tool"),
            FlagArg::value(
                "severity",
                None,
                ArgType::Enum(&["error", "warning", "info"]),
                "filter problems by severity",
            ),
            FlagArg::value(
                "limit",
                None,
                ArgType::Int,
                "maximum number of items to return",
            ),
        ])
        .with_examples(vec![
            "problems",
            "problems list --severity error",
            "problems show 1",
            "problems clear --tool cargo",
        ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        match ctx.args.string("subcommand") {
            None => render_problems_summary(ctx),
            Some("list") => render_problems_list(ctx),
            Some("show") => render_problem_show(ctx),
            Some("clear") => {
                ctx.diagnostics.clear(ctx.args.string("tool"));
                Ok(CommandOutcome::Continue(Output::Nothing))
            }
            Some(other) => Err(format!("unsupported problems subcommand '{other}'")),
        }
    }
}

fn render_problems_summary(ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
    let mut by_severity = BTreeMap::<String, usize>::new();
    let mut by_tool = BTreeMap::<String, usize>::new();
    for item in ctx.diagnostics.items() {
        *by_severity.entry(item.severity.clone()).or_default() += 1;
        *by_tool.entry(item.tool.clone()).or_default() += 1;
    }

    if ctx.output_mode == crate::output::OutputMode::Text {
        let mut lines = vec![format!(
            "problems: {} errors, {} warnings, {} info",
            by_severity.get("error").copied().unwrap_or(0),
            by_severity.get("warning").copied().unwrap_or(0),
            by_severity.get("info").copied().unwrap_or(0),
        )];
        for (tool, count) in by_tool {
            lines.push(format!("  {tool}: {count}"));
        }
        return Ok(CommandOutcome::Continue(Output::text(format!(
            "{}\n",
            lines.join("\n")
        ))));
    }

    let mut root = OutputRecord::new();
    root.insert(
        "by_severity".to_string(),
        OutputValue::Object(
            by_severity
                .into_iter()
                .map(|(key, value)| {
                    (
                        key,
                        OutputValue::Integer(i64::try_from(value).unwrap_or(i64::MAX)),
                    )
                })
                .collect(),
        ),
    );
    root.insert(
        "by_tool".to_string(),
        OutputValue::Object(
            by_tool
                .into_iter()
                .map(|(key, value)| {
                    (
                        key,
                        OutputValue::Integer(i64::try_from(value).unwrap_or(i64::MAX)),
                    )
                })
                .collect(),
        ),
    );
    Ok(CommandOutcome::Continue(Output::Value(OutputValue::from(
        root,
    ))))
}

fn render_problems_list(ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
    let limit = ctx
        .args
        .int("limit")
        .map(|value| usize::try_from(value).map_err(|_| "limit is too large".to_string()))
        .transpose()?;
    let items = ctx.diagnostics.filtered_items(
        ctx.args.string("path"),
        ctx.args.string("tool"),
        ctx.args.string("severity"),
        limit,
    )?;

    if ctx.output_mode == crate::output::OutputMode::Text {
        let text = items
            .iter()
            .map(|item| {
                format!(
                    "#{}  {:<7} {:<8} {}:{}:{}  {}",
                    item.id,
                    item.severity,
                    item.tool,
                    item.path.clone().unwrap_or_default(),
                    item.line.unwrap_or_default(),
                    item.column.unwrap_or_default(),
                    item.message
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        return Ok(CommandOutcome::Continue(Output::text(format!("{text}\n"))));
    }

    let rows = items.into_iter().map(problem_to_record).collect::<Vec<_>>();
    let mut root = OutputRecord::new();
    root.insert(
        "items".to_string(),
        OutputValue::Array(rows.into_iter().map(OutputValue::from).collect()),
    );
    Ok(CommandOutcome::Continue(Output::Value(OutputValue::from(
        root,
    ))))
}

fn render_problem_show(ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
    let id = ctx
        .args
        .string("value")
        .ok_or_else(|| "problems show requires an id".to_string())?
        .parse::<u64>()
        .map_err(|_| "problems show id must be an integer".to_string())?;
    let item = ctx
        .diagnostics
        .items()
        .iter()
        .find(|problem| problem.id == id)
        .ok_or_else(|| format!("problem #{id} not found"))?;

    if ctx.output_mode == crate::output::OutputMode::Text {
        let mut lines = vec![format!("#{}  {}  {}", item.id, item.severity, item.tool)];
        if let Some(path) = &item.path {
            lines.push(format!(
                "{}:{}:{}",
                path,
                item.line.unwrap_or_default(),
                item.column.unwrap_or_default()
            ));
        }
        lines.push(String::new());
        lines.push(item.message.clone());
        if let Some(snippet) = &item.snippet {
            lines.push(String::new());
            lines.push(snippet.clone());
        }
        if let Some(hint) = &item.hint {
            lines.push(String::new());
            lines.push(format!("hint: {hint}"));
        }
        lines.push(format!("source_run_id: {}", item.source_run_id));
        return Ok(CommandOutcome::Continue(Output::text(format!(
            "{}\n",
            lines.join("\n")
        ))));
    }

    Ok(CommandOutcome::Continue(Output::Value(OutputValue::from(
        problem_to_record(item),
    ))))
}

fn problem_to_record(item: &Problem) -> OutputRecord {
    let mut row = OutputRecord::new();
    row.insert(
        "id".to_string(),
        OutputValue::Integer(i64::try_from(item.id).unwrap_or(i64::MAX)),
    );
    row.insert("tool".to_string(), OutputValue::from(item.tool.clone()));
    row.insert(
        "severity".to_string(),
        OutputValue::from(item.severity.clone()),
    );
    row.insert(
        "message".to_string(),
        OutputValue::from(item.message.clone()),
    );
    row.insert(
        "path".to_string(),
        item.path
            .clone()
            .map(OutputValue::from)
            .unwrap_or(OutputValue::Null),
    );
    row.insert(
        "line".to_string(),
        item.line
            .map(|value| OutputValue::Integer(i64::try_from(value).unwrap_or(i64::MAX)))
            .unwrap_or(OutputValue::Null),
    );
    row.insert(
        "column".to_string(),
        item.column
            .map(|value| OutputValue::Integer(i64::try_from(value).unwrap_or(i64::MAX)))
            .unwrap_or(OutputValue::Null),
    );
    row.insert(
        "code".to_string(),
        item.code
            .clone()
            .map(OutputValue::from)
            .unwrap_or(OutputValue::Null),
    );
    row.insert(
        "snippet".to_string(),
        item.snippet
            .clone()
            .map(OutputValue::from)
            .unwrap_or(OutputValue::Null),
    );
    row.insert(
        "hint".to_string(),
        item.hint
            .clone()
            .map(OutputValue::from)
            .unwrap_or(OutputValue::Null),
    );
    row.insert(
        "source_run_id".to_string(),
        OutputValue::from(item.source_run_id.clone()),
    );
    row
}

#[cfg(test)]
mod tests {
    use crate::{
        audit::AuditLogger,
        builtins::test_support::{TestDirs, canonical},
        builtins::{BuiltinOutcome, execute_with_stdin},
        command::CommandOutcome,
        diagnostics::DiagnosticsStore,
        edit_state::EditState,
        history::HistoryStore,
        job_manager::JobManager,
        output::{Output, OutputMode},
        parser::ParsedCommand,
    };
    use std::{collections::HashMap, fs, path::PathBuf};

    struct Harness {
        _dirs: TestDirs,
        cwd: PathBuf,
        policy: crate::capability::CapabilityPolicy,
        edit_state: EditState,
        env_vars: HashMap<String, String>,
        history: HistoryStore,
        jobs: JobManager,
        audit: AuditLogger,
        diagnostics: DiagnosticsStore,
    }

    impl Harness {
        fn new() -> Self {
            let dirs = TestDirs::new();
            fs::write(
                dirs.root.join(".tsh-policy.toml"),
                "[external]\nallow = [\"cmd\"]\n",
            )
            .expect("policy file should be written");
            let cwd = canonical(&dirs.root);
            let policy = crate::capability::CapabilityPolicy::load(cwd.clone()).expect("policy");
            let audit = AuditLogger::new(policy.workspace_root());
            Self {
                _dirs: dirs,
                cwd,
                policy,
                edit_state: EditState::new(),
                env_vars: HashMap::new(),
                history: HistoryStore::new(),
                jobs: JobManager::new(),
                audit,
                diagnostics: DiagnosticsStore::new(),
            }
        }

        fn execute(
            &mut self,
            command: ParsedCommand,
            output_mode: OutputMode,
        ) -> Result<BuiltinOutcome, String> {
            execute_with_stdin(
                &command,
                &mut self.cwd,
                &self.policy,
                output_mode,
                &mut self.edit_state,
                &mut self.env_vars,
                &mut self.history,
                &mut self.jobs,
                &mut self.audit,
                &mut self.diagnostics,
                None,
            )
        }
    }

    #[test]
    fn problems_lists_and_clears_items() {
        let mut harness = Harness::new();
        harness
            .diagnostics
            .add_problem(crate::diagnostics::Problem {
                id: 1,
                tool: "cargo".to_string(),
                severity: "error".to_string(),
                message: "expected `;`".to_string(),
                path: Some("/src/main.rs".to_string()),
                line: Some(3),
                column: Some(5),
                code: None,
                snippet: Some("x".to_string()),
                hint: Some("add `;`".to_string()),
                source_run_id: "run-1".to_string(),
            });

        let listed = harness
            .execute(
                ParsedCommand {
                    program: "problems".to_string(),
                    args: vec![
                        "list".to_string(),
                        "--severity".to_string(),
                        "error".to_string(),
                    ],
                },
                OutputMode::Json,
            )
            .expect("problems list should succeed");
        match listed {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(value)),
                ..
            } => {
                let rendered = Output::Value(value)
                    .render(OutputMode::Json)
                    .expect("json render should succeed")
                    .expect("json output should exist");
                assert!(rendered.contains("\"expected `;`\""));
            }
            _ => panic!("problems list should return structured output"),
        }

        harness
            .execute(
                ParsedCommand {
                    program: "problems".to_string(),
                    args: vec!["clear".to_string()],
                },
                OutputMode::Text,
            )
            .expect("problems clear should succeed");
        assert!(harness.diagnostics.items().is_empty());
    }

    #[test]
    fn run_cargo_check_flows_into_problems_list() {
        if std::process::Command::new("cargo")
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }

        let dirs = TestDirs::new();
        fs::write(
            dirs.root.join(".tsh-policy.toml"),
            "[external]\nallow = [\"cargo\"]\n",
        )
        .expect("policy file should be written");
        fs::create_dir_all(dirs.root.join("src")).expect("src dir should exist");
        fs::write(
            dirs.root.join("Cargo.toml"),
            "[package]\nname = \"diag-fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        )
        .expect("Cargo.toml should be written");
        fs::write(
            dirs.root.join("src").join("main.rs"),
            "fn main() {\n    missing_symbol\n}\n",
        )
        .expect("invalid rust source should be written");

        let cwd = canonical(&dirs.root);
        let policy = crate::capability::CapabilityPolicy::load(cwd.clone()).expect("policy");
        let audit = AuditLogger::new(policy.workspace_root());
        let mut harness = Harness {
            _dirs: dirs,
            cwd,
            policy,
            edit_state: EditState::new(),
            env_vars: HashMap::new(),
            history: HistoryStore::new(),
            jobs: JobManager::new(),
            audit,
            diagnostics: DiagnosticsStore::new(),
        };

        let run_outcome = harness.execute(
            ParsedCommand {
                program: "run".to_string(),
                args: vec!["cargo".to_string(), "check".to_string()],
            },
            OutputMode::Text,
        );
        assert!(
            run_outcome.is_ok(),
            "cargo check should execute even when it fails"
        );

        let listed = harness
            .execute(
                ParsedCommand {
                    program: "problems".to_string(),
                    args: vec![
                        "list".to_string(),
                        "--severity".to_string(),
                        "error".to_string(),
                    ],
                },
                OutputMode::Json,
            )
            .expect("problems list should succeed");

        match listed {
            BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(value)),
                ..
            } => {
                let rendered = Output::Value(value)
                    .render(OutputMode::Json)
                    .expect("json render should succeed")
                    .expect("json output should exist");
                assert!(rendered.contains("\"tool\": \"cargo\""));
                assert!(rendered.contains("\"severity\": \"error\""));
            }
            _ => panic!("problems list should return structured output"),
        }
    }
}
