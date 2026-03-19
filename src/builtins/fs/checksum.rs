use crate::{
    builtins::fs::{parse_non_negative_int, stat::render_collection_output},
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    output::{OutputRecord, OutputValue},
    typed_args::ArgType,
};
use sha1::{Digest as Sha1Digest, Sha1};
use sha2::Sha256;
use std::fs;

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(ChecksumCommand))?;
    Ok(())
}

struct ChecksumCommand;

impl Command for ChecksumCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("checksum", "calculate file checksums")
            .with_positionals(vec![PositionalArg::remaining(
                "paths",
                ArgType::Path,
                "one or more files to hash",
            )])
            .with_flags(vec![
                FlagArg::value(
                    "algo",
                    None,
                    ArgType::Enum(&["sha256", "sha1", "md5"]),
                    "digest algorithm",
                ),
                FlagArg::value(
                    "limit",
                    None,
                    ArgType::Int,
                    "maximum number of items to return",
                ),
            ])
            .with_examples(vec![
                "checksum src/main.rs",
                "checksum --algo sha1 Cargo.toml",
            ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let paths = ctx
            .args
            .strings("paths")
            .ok_or_else(|| "missing required argument 'paths'".to_string())?;
        let limit = ctx
            .args
            .int("limit")
            .map(|value| parse_non_negative_int(value, "limit"))
            .transpose()?;
        let algo = ctx.args.string("algo").unwrap_or("sha256");
        let truncated = limit.is_some_and(|value| value < paths.len());

        let mut items = Vec::new();
        for target in paths.into_iter().take(limit.unwrap_or(usize::MAX)) {
            let path = ctx
                .policy
                .resolve_existing_path(ctx.cwd.as_path(), Some(target))?;
            let display_path = ctx.display_path(&path);
            let metadata = fs::metadata(&path)
                .map_err(|error| format!("failed to inspect '{display_path}': {error}"))?;
            if metadata.is_dir() {
                return Err(format!(
                    "checksum only supports files: '{display_path}' is a directory"
                ));
            }

            let bytes = fs::read(&path)
                .map_err(|error| format!("failed to read '{display_path}': {error}"))?;
            let mut item = OutputRecord::new();
            item.insert("path".to_string(), OutputValue::from(display_path));
            item.insert("algo".to_string(), OutputValue::from(algo));
            item.insert(
                "digest".to_string(),
                OutputValue::from(compute_digest(algo, &bytes)),
            );
            items.push(item);
        }

        Ok(CommandOutcome::Continue(render_collection_output(
            ctx.output_mode,
            items,
            truncated,
        )))
    }
}

fn compute_digest(algo: &str, bytes: &[u8]) -> String {
    match algo {
        "sha1" => {
            let mut hasher = Sha1::new();
            hasher.update(bytes);
            format!("{:x}", hasher.finalize())
        }
        "md5" => format!("{:x}", md5::compute(bytes)),
        _ => {
            let mut hasher = Sha256::new();
            hasher.update(bytes);
            format!("{:x}", hasher.finalize())
        }
    }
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
    fn checksum_reports_a_digest() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("sample.txt"), "hello\n").expect("fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let outcome = execute_once(
            &ParsedCommand {
                program: "checksum".to_string(),
                args: vec!["sample.txt".to_string(), "--json".to_string()],
            },
            &mut cwd,
            &policy,
            OutputMode::Text,
        )
        .expect("checksum should succeed");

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
                assert!(rendered.contains("\"algo\": \"sha256\""));
                assert!(rendered.contains("\"digest\":"));
            }
            _ => panic!("checksum should return structured output"),
        }
    }
}
