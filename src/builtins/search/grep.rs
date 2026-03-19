use super::{SearchOptions, render_search_output, run_search};
use crate::{
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    typed_args::ArgType,
};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(GrepCommand::new("grep")))?;
    registry.register(Box::new(GrepCommand::new("rg")))?;
    Ok(())
}

struct GrepCommand {
    name: &'static str,
}

impl GrepCommand {
    fn new(name: &'static str) -> Self {
        Self { name }
    }
}

impl Command for GrepCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new(self.name, "search file contents")
            .with_positionals(vec![
                PositionalArg::required("pattern", ArgType::String, "search pattern"),
                PositionalArg::remaining("paths", ArgType::Path, "search paths"),
            ])
            .with_flags(vec![
                FlagArg::switch("ignore-case", Some('i'), "match without case sensitivity"),
                FlagArg::switch("fixed", Some('F'), "treat the pattern as a literal"),
                FlagArg::switch("word", Some('w'), "match whole words only"),
                FlagArg::switch("line-regexp", Some('x'), "match whole lines only"),
                FlagArg::switch("files-only", Some('l'), "print matching file paths only"),
                FlagArg::switch(
                    "files-without-match",
                    None,
                    "print non-matching file paths only",
                ),
                FlagArg::switch("count", Some('c'), "print match counts per file"),
                FlagArg::value(
                    "context",
                    Some('C'),
                    ArgType::Int,
                    "context lines before and after matches",
                ),
                FlagArg::value(
                    "after",
                    Some('A'),
                    ArgType::Int,
                    "lines of trailing context",
                ),
                FlagArg::value(
                    "before",
                    Some('B'),
                    ArgType::Int,
                    "lines of leading context",
                ),
                FlagArg::switch("column", None, "include the match column"),
                FlagArg::switch("hidden", None, "include hidden files"),
                FlagArg::value("max-count", None, ArgType::Int, "maximum matches per file"),
                FlagArg::value("max-depth", None, ArgType::Int, "maximum search depth"),
                FlagArg::value(
                    "include",
                    None,
                    ArgType::String,
                    "include only matching globs",
                ),
                FlagArg::value("exclude", None, ArgType::String, "exclude matching globs"),
                FlagArg::value(
                    "glob",
                    Some('g'),
                    ArgType::String,
                    "include or exclude glob",
                ),
                FlagArg::value(
                    "sort",
                    None,
                    ArgType::Enum(&["none", "path"]),
                    "sort output",
                ),
                FlagArg::value(
                    "sortr",
                    None,
                    ArgType::Enum(&["none", "path"]),
                    "reverse sort output",
                ),
            ])
            .with_examples(vec![
                "grep \"fn main\" src",
                "grep -i \"todo\" --include \"*.rs\"",
                "rg -F \"exact string\" README.md",
            ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let options = SearchOptions::from_context(ctx)?;
        let results = run_search(ctx, &options)?;
        Ok(CommandOutcome::Continue(render_search_output(
            ctx.output_mode,
            &results,
            &options,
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
    fn grep_finds_matches_in_text_mode() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("search.txt"), "alpha\nbeta\nalphabet\n")
            .expect("search fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "grep".to_string(),
            args: vec!["alpha".to_string(), "search.txt".to_string()],
        };
        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("grep should succeed");
        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => {
                assert!(text.contains("/search.txt:1:alpha"));
                assert!(text.contains("/search.txt:3:alphabet"));
            }
            _ => panic!("grep should return text output"),
        }
    }

    #[test]
    fn rg_alias_uses_the_same_search_implementation() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("alias.txt"), "todo\nDONE\n")
            .expect("alias fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "rg".to_string(),
            args: vec![
                "done".to_string(),
                "alias.txt".to_string(),
                "--ignore-case".to_string(),
            ],
        };
        let outcome =
            execute_once(&command, &mut cwd, &policy, OutputMode::Text).expect("rg should succeed");
        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => assert!(text.contains("/alias.txt:2:DONE")),
            _ => panic!("rg should reuse grep text output"),
        }
    }

    #[test]
    fn grep_emits_structured_matches_in_json_mode() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("json-search.txt"), "alpha\nbeta\nalphabet\n")
            .expect("json fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "grep".to_string(),
            args: vec![
                "alpha".to_string(),
                "json-search.txt".to_string(),
                "--json".to_string(),
            ],
        };
        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("grep should succeed");
        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(value)),
                output_mode,
                ..
            } => {
                assert_eq!(output_mode, OutputMode::Json);
                let rendered = Output::Value(value)
                    .render(OutputMode::Json)
                    .expect("grep value should render")
                    .expect("grep value should produce json");
                assert!(rendered.contains("\"matches\""));
                assert!(rendered.contains("\"path\": \"/json-search.txt\""));
                assert!(rendered.contains("\"line\": 1"));
            }
            _ => panic!("grep should produce structured json output"),
        }
    }

    #[test]
    fn grep_supports_files_only_and_count_modes() {
        let dirs = TestDirs::new();
        fs::write(dirs.root.join("one.txt"), "todo\n").expect("first fixture should be written");
        fs::write(dirs.root.join("two.txt"), "nothing here\n")
            .expect("second fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let files_only = ParsedCommand {
            program: "grep".to_string(),
            args: vec![
                "todo".to_string(),
                ".".to_string(),
                "--files-only".to_string(),
                "--sort".to_string(),
                "path".to_string(),
            ],
        };
        let count = ParsedCommand {
            program: "grep".to_string(),
            args: vec![
                "todo".to_string(),
                ".".to_string(),
                "--count".to_string(),
                "--sort".to_string(),
                "path".to_string(),
            ],
        };
        let files_only_out = execute_once(&files_only, &mut cwd, &policy, OutputMode::Text)
            .expect("files-only grep should succeed");
        let count_out = execute_once(&count, &mut cwd, &policy, OutputMode::Text)
            .expect("count grep should succeed");
        match files_only_out {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => assert!(text.contains("/one.txt")),
            _ => panic!("files-only grep should return text output"),
        }
        match count_out {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => assert!(text.contains("/one.txt:1")),
            _ => panic!("count grep should return text output"),
        }
    }
}
