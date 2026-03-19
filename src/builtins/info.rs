mod echo;
mod env;
mod exit;
mod help;
mod history;
mod inspect;
mod test;
mod which;

use crate::{
    capability::{CapabilityPolicy, display_path},
    command::{CommandRegistry, CommandSignature, FlagArg, FlagKind, PositionalArg},
    output::{OutputRecord, OutputValue},
    typed_args::ArgType,
};
use std::{
    env as std_env,
    path::{Path, PathBuf},
};

pub(crate) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    echo::register(registry)?;
    env::register(registry)?;
    which::register(registry)?;
    inspect::register(registry)?;
    history::register(registry)?;
    test::register(registry)?;
    help::register(registry)?;
    exit::register(registry)?;
    Ok(())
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

    let paths = std_env::var_os("PATH")?;
    let candidates = windows_candidates(command);

    for base in std_env::split_paths(&paths) {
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

    let extensions = std_env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string());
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
