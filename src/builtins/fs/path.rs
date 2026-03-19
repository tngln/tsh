use crate::{
    builtins::fs::normalize_relative_path,
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, PositionalArg,
    },
    output::{Output, OutputRecord, OutputValue},
    typed_args::ArgType,
};
use std::path::{Path, PathBuf};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(PathCommand))?;
    Ok(())
}

struct PathCommand;

impl Command for PathCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("path", "path utility helpers")
            .with_positionals(vec![
                PositionalArg::required("subcommand", ArgType::String, "path subcommand"),
                PositionalArg::optional("input", ArgType::Path, "input path"),
                PositionalArg::remaining("parts", ArgType::String, "extra path parts for join"),
            ])
            .with_examples(vec![
                "path basename src/main.rs",
                "path dirname src/main.rs",
                "path normalize .\\src\\..\\src\\main.rs",
                "path join src builtins edit.rs",
            ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        if ctx.stdin.is_some() {
            return Err("unused stdin: path does not read stdin".to_string());
        }
        let subcommand = ctx
            .args
            .string("subcommand")
            .expect("typed arguments guarantee required subcommand");
        let value = match subcommand {
            "basename" => {
                let path = resolve_input_path(ctx)?;
                path.file_name()
                    .map(|value| value.to_string_lossy().to_string())
                    .unwrap_or_default()
            }
            "dirname" => {
                let path = resolve_input_path(ctx)?;
                let relative = path.strip_prefix(ctx.policy.workspace_root()).map_err(|_| {
                    format!("path '{}' escapes the workspace root", path.display())
                })?;
                let parent = relative.parent().unwrap_or(Path::new(""));
                normalize_relative_path(parent)
            }
            "ext" => {
                let path = resolve_input_path(ctx)?;
                path.extension()
                    .map(|value| value.to_string_lossy().to_string())
                    .unwrap_or_default()
            }
            "stem" => {
                let path = resolve_input_path(ctx)?;
                path.file_stem()
                    .map(|value| value.to_string_lossy().to_string())
                    .unwrap_or_default()
            }
            "normalize" => {
                let path = resolve_input_path(ctx)?;
                let relative = path.strip_prefix(ctx.policy.workspace_root()).map_err(|_| {
                    format!("path '{}' escapes the workspace root", path.display())
                })?;
                normalize_relative_path(relative)
            }
            "join" => {
                let base = resolve_input_path(ctx)?;
                let mut joined = base;
                if let Some(parts) = ctx.args.strings("parts") {
                    for part in parts {
                        joined.push(part);
                    }
                }
                let resolved = ctx
                    .policy
                    .resolve_path(ctx.cwd.as_path(), Some(&joined.to_string_lossy()))?;
                let relative = resolved
                    .strip_prefix(ctx.policy.workspace_root())
                    .map_err(|_| format!("path '{}' escapes the workspace root", resolved.display()))?;
                normalize_relative_path(relative)
            }
            _ => {
                return Err(
                    "unsupported path subcommand; expected one of: basename, dirname, ext, stem, normalize, join"
                        .to_string(),
                )
            }
        };

        if matches!(ctx.output_mode, crate::output::OutputMode::Text) {
            return Ok(CommandOutcome::Continue(Output::text(value)));
        }

        let mut record = OutputRecord::new();
        record.insert("value".to_string(), OutputValue::from(value));
        Ok(CommandOutcome::Continue(Output::Value(OutputValue::from(
            record,
        ))))
    }
}

fn resolve_input_path(ctx: &CommandContext<'_>) -> Result<PathBuf, String> {
    let input = ctx
        .args
        .string("input")
        .ok_or_else(|| "missing required argument 'input'".to_string())?;
    ctx.policy.resolve_path(ctx.cwd.as_path(), Some(input))
}

#[cfg(test)]
mod tests {
    use crate::{
        builtins::test_support::{TestDirs, canonical, execute_once},
        command::CommandOutcome,
        output::{Output, OutputMode},
        parser::ParsedCommand,
    };
    use std::fs;

    #[test]
    fn path_basename_returns_the_last_component() {
        let dirs = TestDirs::new();
        fs::create_dir_all(dirs.root.join("src")).expect("fixture directory should exist");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let outcome = execute_once(
            &ParsedCommand {
                program: "path".to_string(),
                args: vec!["basename".to_string(), "src/main.rs".to_string()],
            },
            &mut cwd,
            &policy,
            OutputMode::Text,
        )
        .expect("path basename should succeed");

        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => assert_eq!(text.trim(), "main.rs"),
            _ => panic!("path basename should return text output"),
        }
    }

    #[test]
    fn path_join_normalizes_relative_segments() {
        let dirs = TestDirs::new();
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let outcome = execute_once(
            &ParsedCommand {
                program: "path".to_string(),
                args: vec![
                    "join".to_string(),
                    "src".to_string(),
                    "..".to_string(),
                    "Cargo.toml".to_string(),
                    "--json".to_string(),
                ],
            },
            &mut cwd,
            &policy,
            OutputMode::Text,
        )
        .expect("path join should succeed");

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
                assert!(rendered.contains("\"value\": \"/Cargo.toml\""));
            }
            _ => panic!("path join should return structured output"),
        }
    }
}
