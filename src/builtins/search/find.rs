use super::{FindOptions, collect_find_entries, render_find_output};
use crate::{
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    typed_args::ArgType,
};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(FindCommand))?;
    Ok(())
}

struct FindCommand;

impl Command for FindCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("find", "find files and directories")
            .with_positionals(vec![PositionalArg::optional(
                "path",
                ArgType::Path,
                "search root",
            )])
            .with_flags(vec![
                FlagArg::value("name", None, ArgType::String, "file name glob"),
                FlagArg::value("type", None, ArgType::Enum(&["f", "d"]), "entry type"),
                FlagArg::value("ext", None, ArgType::String, "file extension without dot"),
                FlagArg::value("max-depth", Some('L'), ArgType::Int, "maximum search depth"),
                FlagArg::value(
                    "size",
                    None,
                    ArgType::String,
                    "size filter such as +10K or -1M",
                ),
            ])
            .with_examples(vec![
                "find . --name \"*.rs\"",
                "find src --type f --ext rs",
                "find . --type d --max-depth 2",
            ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        if ctx.stdin.is_some() {
            return Err("unused stdin: find does not read stdin".to_string());
        }
        let options = FindOptions::from_context(ctx)?;
        let entries = collect_find_entries(ctx, &options)?;
        Ok(CommandOutcome::Continue(render_find_output(
            ctx.output_mode,
            &entries,
        )))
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
    fn find_filters_by_name_type_and_extension() {
        let dirs = TestDirs::new();
        fs::create_dir_all(dirs.root.join("src")).expect("src dir should be created");
        fs::create_dir_all(dirs.root.join("doc")).expect("doc dir should be created");
        fs::write(dirs.root.join("src").join("main.rs"), "fn main() {}\n")
            .expect("rust file should be written");
        fs::write(dirs.root.join("doc").join("plan.md"), "# plan\n")
            .expect("doc file should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "find".to_string(),
            args: vec![
                ".".to_string(),
                "--type".to_string(),
                "f".to_string(),
                "--ext".to_string(),
                "rs".to_string(),
                "--name".to_string(),
                "*.rs".to_string(),
            ],
        };
        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("find should succeed");
        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => {
                assert!(text.contains("/src/main.rs"));
                assert!(!text.contains("/doc/plan.md"));
            }
            _ => panic!("find should return text output"),
        }
    }

    #[test]
    fn find_emits_structured_entries_in_json_mode() {
        let dirs = TestDirs::new();
        fs::create_dir_all(dirs.root.join("src")).expect("src dir should be created");
        fs::write(dirs.root.join("src").join("main.rs"), "fn main() {}\n")
            .expect("rust file should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "find".to_string(),
            args: vec![".".to_string(), "--json".to_string()],
        };
        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("find should succeed");
        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(value)),
                output_mode,
                ..
            } => {
                assert_eq!(output_mode, OutputMode::Json);
                let rendered = Output::Value(value)
                    .render(OutputMode::Json)
                    .expect("find value should render")
                    .expect("find value should produce json");
                assert!(rendered.contains("\"entries\""));
                assert!(rendered.contains("\"path\": \"/src/main.rs\""));
            }
            _ => panic!("find should produce structured json output"),
        }
    }
}
