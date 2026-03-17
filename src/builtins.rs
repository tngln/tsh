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
        let mut cwd = workspace_root;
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
        let mut cwd = workspace_root;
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
        let mut cwd = workspace_root;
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
}
