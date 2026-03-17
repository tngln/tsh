use crate::{
    capability::{CapabilityPolicy, display_path},
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        FlagKind, PositionalArg,
    },
    output::{Output, OutputRecord, OutputValue},
    typed_args::ArgType,
};
use std::{
    env,
    path::{Path, PathBuf},
};

pub(crate) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(EchoCommand))?;
    registry.register(Box::new(WhichCommand))?;
    registry.register(Box::new(InspectCommand))?;
    registry.register(Box::new(HelpCommand))?;
    registry.register(Box::new(ExitCommand))?;
    Ok(())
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

            if ctx.output_mode != crate::output::OutputMode::Text {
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

        if ctx.output_mode != crate::output::OutputMode::Text {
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
    use crate::{
        builtins::test_support::execute_once,
        command::CommandOutcome,
        output::{Output, OutputMode},
        parser::ParsedCommand,
    };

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
            crate::builtins::BuiltinOutcome::Executed {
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
            crate::builtins::BuiltinOutcome::Executed {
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
}
