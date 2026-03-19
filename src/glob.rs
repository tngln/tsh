use crate::{
    capability::CapabilityPolicy,
    command::{CommandRegistry, FlagKind},
    parser::ParsedCommand,
    typed_args::ArgType,
};
use globset::Glob;
use std::{
    fs,
    path::{Path, PathBuf},
};

pub fn expand_command_globs(
    command: &ParsedCommand,
    cwd: &Path,
    policy: &CapabilityPolicy,
    registry: &CommandRegistry,
) -> Result<ParsedCommand, String> {
    let Some(builtin) = registry.get(&command.program) else {
        return Ok(command.clone());
    };

    let signature = builtin.signature();
    let mut expanded = Vec::new();
    let mut positional_index = 0usize;
    let mut index = 0usize;

    while index < command.args.len() {
        let token = &command.args[index];

        if let Some(flag_name) = token.strip_prefix("--") {
            let (name, inline_value) = match flag_name.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (flag_name, None),
            };
            if let Some(flag) = signature
                .flags
                .iter()
                .find(|candidate| candidate.long == name)
            {
                expanded.push(token.clone());
                if inline_value.is_none() && matches!(flag.kind, FlagKind::Value(_)) {
                    index += 1;
                    let value = command
                        .args
                        .get(index)
                        .ok_or_else(|| format!("flag '--{name}' requires a value"))?;
                    expanded.push(value.clone());
                }
                index += 1;
                continue;
            }
        }

        if token.starts_with('-') && token.len() == 2 {
            let short = token
                .chars()
                .nth(1)
                .expect("short flags always include a flag character");
            if let Some(flag) = signature
                .flags
                .iter()
                .find(|candidate| candidate.short == Some(short))
            {
                expanded.push(token.clone());
                if matches!(flag.kind, FlagKind::Value(_)) {
                    index += 1;
                    let value = command
                        .args
                        .get(index)
                        .ok_or_else(|| format!("flag '-{short}' requires a value"))?;
                    expanded.push(value.clone());
                }
                index += 1;
                continue;
            }
        }

        let positional = signature.positionals.get(positional_index).or_else(|| {
            signature
                .positionals
                .iter()
                .find(|positional| positional.variadic)
        });

        if let Some(positional) = positional {
            if matches!(positional.kind, ArgType::Path) && contains_glob_pattern(token) {
                let matches = expand_single_glob(token, cwd, policy)?;
                expanded.extend(matches);
            } else {
                expanded.push(token.clone());
            }

            if !positional.variadic {
                positional_index += 1;
            }
        } else {
            expanded.push(token.clone());
        }

        index += 1;
    }

    Ok(ParsedCommand {
        program: command.program.clone(),
        args: expanded,
    })
}

fn expand_single_glob(
    pattern: &str,
    cwd: &Path,
    policy: &CapabilityPolicy,
) -> Result<Vec<String>, String> {
    let normalized_pattern = pattern.replace('\\', "/");
    let matcher = Glob::new(&normalized_pattern)
        .map_err(|error| format!("invalid glob '{pattern}': {error}"))?
        .compile_matcher();

    let mut matches = collect_descendants(cwd)?
        .into_iter()
        .filter(|path| policy.ensure_in_workspace(path).is_ok())
        .filter_map(|path| {
            let relative = path.strip_prefix(cwd).ok()?;
            let display = to_slash_path(relative);
            matcher.is_match(relative).then_some(display)
        })
        .collect::<Vec<_>>();

    matches.sort();

    if matches.is_empty() {
        return Err(format!("glob '{pattern}' matched no paths"));
    }

    Ok(matches)
}

fn to_slash_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn collect_descendants(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut entries = Vec::new();
    collect_descendants_into(root, root, &mut entries)?;
    Ok(entries)
}

fn collect_descendants_into(
    root: &Path,
    current: &Path,
    entries: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let mut children = fs::read_dir(current)
        .map_err(|error| format!("failed to list '{}': {error}", root.display()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("failed to enumerate '{}': {error}", root.display()))?;
    children.sort_by_key(|entry| entry.file_name().to_string_lossy().to_ascii_lowercase());

    for child in children {
        let path = child.path();
        entries.push(path.clone());
        if child
            .file_type()
            .map_err(|error| format!("failed to inspect '{}': {error}", path.display()))?
            .is_dir()
        {
            collect_descendants_into(root, &path, entries)?;
        }
    }

    Ok(())
}

fn contains_glob_pattern(value: &str) -> bool {
    value.contains('*')
        || value.contains('?')
        || value.contains('[')
        || value.contains(']')
        || value.contains('{')
        || value.contains('}')
}

#[cfg(test)]
mod tests {
    use super::expand_command_globs;
    use crate::{
        builtins,
        builtins::test_support::{TestDirs, canonical},
        capability::CapabilityPolicy,
        parser::ParsedCommand,
    };

    #[test]
    fn leaves_non_path_arguments_untouched() {
        let dirs = TestDirs::new();
        let cwd = canonical(&dirs.root);
        let policy = CapabilityPolicy::from_env(cwd.clone());
        let registry = builtins::registry().expect("registry should build");

        let expanded = expand_command_globs(
            &ParsedCommand {
                program: "grep".to_string(),
                args: vec!["*.rs".to_string(), ".".to_string()],
            },
            &cwd,
            &policy,
            &registry,
        )
        .expect("grep pattern should not be expanded");

        assert_eq!(expanded.args, vec!["*.rs".to_string(), ".".to_string()]);
    }

    #[test]
    fn rejects_empty_glob_matches() {
        let dirs = TestDirs::new();
        let cwd = canonical(&dirs.root);
        let policy = CapabilityPolicy::from_env(cwd.clone());
        let registry = builtins::registry().expect("registry should build");

        let error = expand_command_globs(
            &ParsedCommand {
                program: "cat".to_string(),
                args: vec!["src/*.rs".to_string()],
            },
            &cwd,
            &policy,
            &registry,
        )
        .expect_err("empty glob should fail");

        assert!(error.contains("matched no paths"));
    }
}
