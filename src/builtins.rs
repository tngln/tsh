use crate::{
    capability::{display_path, CapabilityPolicy},
    parser::ParsedCommand,
};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

pub enum BuiltinOutcome {
    Continue,
    Exit,
    Unhandled,
}

const BUILTINS: &[&str] = &[
    "cat", "cd", "echo", "exit", "help", "inspect", "ls", "pwd", "read", "which",
];

pub fn execute(
    command: &ParsedCommand,
    cwd: &mut PathBuf,
    policy: &CapabilityPolicy,
) -> Result<BuiltinOutcome, String> {
    match command.program.to_ascii_lowercase().as_str() {
        "pwd" => {
            println!("{}", display_path(cwd));
            Ok(BuiltinOutcome::Continue)
        }
        "cd" => {
            let target = one_arg(&command.args, "cd <path>")?;
            *cwd = policy.resolve_existing_path(cwd, Some(target))?;
            Ok(BuiltinOutcome::Continue)
        }
        "ls" => {
            let target = optional_arg(&command.args, "ls [path]")?;
            list_directory(policy.resolve_existing_path(cwd, target)?)?;
            Ok(BuiltinOutcome::Continue)
        }
        "cat" => {
            let target = one_arg(&command.args, "cat <path>")?;
            let path = policy.resolve_existing_path(cwd, Some(target))?;
            let content = fs::read_to_string(&path)
                .map_err(|error| format!("failed to read '{}': {error}", display_path(&path)))?;
            print!("{content}");
            Ok(BuiltinOutcome::Continue)
        }
        "read" => {
            read_file(command, cwd, policy)?;
            Ok(BuiltinOutcome::Continue)
        }
        "echo" => {
            println!("{}", command.args.join(" "));
            Ok(BuiltinOutcome::Continue)
        }
        "which" => {
            let target = one_arg(&command.args, "which <command>")?;
            print_which(target, policy);
            Ok(BuiltinOutcome::Continue)
        }
        "inspect" => {
            print_inspect(cwd, policy);
            Ok(BuiltinOutcome::Continue)
        }
        "help" => {
            print_help();
            Ok(BuiltinOutcome::Continue)
        }
        "exit" => Ok(BuiltinOutcome::Exit),
        _ => Ok(BuiltinOutcome::Unhandled),
    }
}

fn one_arg<'a>(args: &'a [String], usage: &str) -> Result<&'a str, String> {
    if args.len() != 1 {
        return Err(format!("usage: {usage}"));
    }

    Ok(&args[0])
}

fn optional_arg<'a>(args: &'a [String], usage: &str) -> Result<Option<&'a str>, String> {
    match args {
        [] => Ok(None),
        [value] => Ok(Some(value)),
        _ => Err(format!("usage: {usage}")),
    }
}

fn list_directory(path: PathBuf) -> Result<(), String> {
    let mut entries = fs::read_dir(&path)
        .map_err(|error| format!("failed to list '{}': {error}", display_path(&path)))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("failed to enumerate '{}': {error}", display_path(&path)))?;

    entries.sort_by_key(|entry| entry.file_name().to_string_lossy().to_ascii_lowercase());

    for entry in entries {
        let entry_path = entry.path();
        let metadata = entry
            .metadata()
            .map_err(|error| format!("failed to inspect '{}': {error}", display_path(&entry_path)))?;

        let mut name = entry.file_name().to_string_lossy().to_string();
        if metadata.is_dir() {
            name.push('/');
        }

        let size = if metadata.is_file() { metadata.len() } else { 0 };
        println!("{size:>10}  {name}");
    }

    Ok(())
}

fn read_file(
    command: &ParsedCommand,
    cwd: &Path,
    policy: &CapabilityPolicy,
) -> Result<(), String> {
    if command.args.is_empty() || command.args.len() > 3 {
        return Err("usage: read <path> [start_line] [end_line]".to_string());
    }

    let path = policy.resolve_existing_path(cwd, command.args.first().map(String::as_str))?;
    let content = fs::read_to_string(&path)
        .map_err(|error| format!("failed to read '{}': {error}", display_path(&path)))?;

    let start = command
        .args
        .get(1)
        .map(|value| parse_line_number(value, "start_line"))
        .transpose()?
        .unwrap_or(1);

    let end = command
        .args
        .get(2)
        .map(|value| parse_line_number(value, "end_line"))
        .transpose()?;

    if let Some(end) = end {
        if end < start {
            return Err("end_line must be greater than or equal to start_line".to_string());
        }
    }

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

        println!("{line_number:>6}  {line}");
    }

    Ok(())
}

fn parse_line_number(value: &str, field_name: &str) -> Result<usize, String> {
    let parsed = value
        .parse::<usize>()
        .map_err(|_| format!("{field_name} must be a positive integer"))?;

    if parsed == 0 {
        return Err(format!("{field_name} must be a positive integer"));
    }

    Ok(parsed)
}

fn print_which(command: &str, policy: &CapabilityPolicy) {
    let lowered = command.to_ascii_lowercase();
    if BUILTINS.contains(&lowered.as_str()) {
        println!("{command}: builtin");
        return;
    }

    match find_on_path(command) {
        Some(path) if policy.command_allowed(command) => {
            println!("{}", display_path(&path));
        }
        Some(path) => {
            println!(
                "{} (present on PATH but blocked by policy)",
                display_path(&path)
            );
        }
        None => println!("{command}: not found"),
    }
}

fn print_inspect(cwd: &Path, policy: &CapabilityPolicy) {
    println!("workspace_root = {}", display_path(policy.workspace_root()));
    println!("cwd            = {}", display_path(cwd));

    if policy.allowed_external_commands().is_empty() {
        println!("external       = disabled");
    } else {
        let commands = policy
            .allowed_external_commands()
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        println!("external       = {commands}");
    }
}

fn print_help() {
    println!("tsh builtins:");
    println!("  pwd                    print the current working directory");
    println!("  cd <path>              change directory within the workspace root");
    println!("  ls [path]              list directory contents");
    println!("  cat <path>             print a file as UTF-8 text");
    println!("  read <path> [a] [b]    print numbered file lines, optionally within a range");
    println!("  which <command>        show whether a command is builtin, allowed, or blocked");
    println!("  inspect                print workspace and capability information");
    println!("  echo [args..]          print arguments back to the terminal");
    println!("  help                   show this help text");
    println!("  exit                   leave the shell");
    println!();
    println!("External commands are denied by default.");
    println!("Use TSH_ALLOW_EXTERNAL=git,cargo,rustc to allow specific tools.");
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