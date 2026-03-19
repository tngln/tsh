use super::{TreeOptions, build_tree, render_tree_output};
use crate::{
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    typed_args::ArgType,
};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(TreeCommand))?;
    Ok(())
}

struct TreeCommand;

impl Command for TreeCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("tree", "display a directory tree")
            .with_positionals(vec![PositionalArg::optional(
                "path",
                ArgType::Path,
                "tree root",
            )])
            .with_flags(vec![
                FlagArg::value("depth", Some('L'), ArgType::Int, "maximum depth"),
                FlagArg::value("ignore", Some('I'), ArgType::String, "ignore glob"),
                FlagArg::switch("dirs-only", Some('d'), "show only directories"),
                FlagArg::switch("size", Some('s'), "show file sizes"),
            ])
            .with_examples(vec!["tree", "tree src -L 2", "tree --dirs-only"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        if ctx.stdin.is_some() {
            return Err("unused stdin: tree does not read stdin".to_string());
        }
        let options = TreeOptions::from_context(ctx)?;
        let root = build_tree(ctx, &options)?;
        Ok(CommandOutcome::Continue(render_tree_output(
            ctx.output_mode,
            &root,
            options.show_size,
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
    fn tree_renders_directory_structure_in_text_mode() {
        let dirs = TestDirs::new();
        fs::create_dir_all(dirs.root.join("src").join("nested"))
            .expect("nested dir should be created");
        fs::write(dirs.root.join("src").join("main.rs"), "fn main() {}\n")
            .expect("main file should be written");
        fs::write(
            dirs.root.join("src").join("nested").join("lib.rs"),
            "pub fn lib() {}\n",
        )
        .expect("nested file should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "tree".to_string(),
            args: vec!["src".to_string(), "-L".to_string(), "2".to_string()],
        };
        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("tree should succeed");
        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => {
                assert!(text.contains("src/"));
                assert!(text.contains("main.rs"));
                assert!(text.contains("nested/"));
            }
            _ => panic!("tree should return text output"),
        }
    }

    #[test]
    fn tree_emits_nested_structure_in_json_mode() {
        let dirs = TestDirs::new();
        fs::create_dir_all(dirs.root.join("src")).expect("src dir should be created");
        fs::write(dirs.root.join("src").join("main.rs"), "fn main() {}\n")
            .expect("main file should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "tree".to_string(),
            args: vec!["src".to_string(), "--json".to_string()],
        };
        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("tree should succeed");
        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(value)),
                output_mode,
                ..
            } => {
                assert_eq!(output_mode, OutputMode::Json);
                let rendered = Output::Value(value)
                    .render(OutputMode::Json)
                    .expect("tree value should render")
                    .expect("tree value should produce json");
                assert!(rendered.contains("\"name\": \"src\""));
                assert!(rendered.contains("\"children\""));
                assert!(rendered.contains("\"main.rs\""));
            }
            _ => panic!("tree should produce structured json output"),
        }
    }
}
