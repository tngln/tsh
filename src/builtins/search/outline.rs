use super::{
    detect_outline_language, extract_outline_symbols, parse_non_negative_int, parse_outline_kinds,
    render_outline_output,
};
use crate::{
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    text_io,
    typed_args::ArgType,
};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(OutlineCommand))?;
    Ok(())
}

struct OutlineCommand;

impl Command for OutlineCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("outline", "show a top-level file outline")
            .with_positionals(vec![PositionalArg::required(
                "path",
                ArgType::Path,
                "target source file",
            )])
            .with_flags(vec![
                FlagArg::value(
                    "lang",
                    None,
                    ArgType::Enum(&["auto", "rust", "ts", "js", "go"]),
                    "source language",
                ),
                FlagArg::switch("include-nested", None, "include nested definitions"),
                FlagArg::value("kinds", None, ArgType::String, "comma-separated kinds"),
                FlagArg::value("limit", None, ArgType::Int, "maximum number of symbols"),
            ])
            .with_examples(vec![
                "outline src/parser.rs",
                "outline src/parser.rs --lang rust",
                "outline src/main.ts --kinds function,class",
            ])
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
        let language = detect_outline_language(ctx, &path)?;
        let kinds = parse_outline_kinds(ctx.args.string("kinds"));
        let limit = ctx
            .args
            .int("limit")
            .map(|value| parse_non_negative_int(value, "limit"))
            .transpose()?;
        let include_nested = ctx.args.flag_enabled("include-nested");
        let mut symbols = extract_outline_symbols(&content, &language, include_nested);
        if !kinds.is_empty() {
            symbols.retain(|symbol| kinds.iter().any(|kind| kind == &symbol.kind));
        }
        if let Some(limit) = limit {
            symbols.truncate(limit);
        }

        Ok(CommandOutcome::Continue(render_outline_output(
            ctx.output_mode,
            &display_path,
            &language,
            &symbols,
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
    fn outline_reports_top_level_rust_symbols() {
        let dirs = TestDirs::new();
        fs::write(
            dirs.root.join("outline.rs"),
            "struct Parser {}\n\nfn parse() {}\nconst VALUE: i32 = 1;\n",
        )
        .expect("outline fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "outline".to_string(),
            args: vec!["outline.rs".to_string()],
        };
        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("outline should succeed");
        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                ..
            } => {
                assert!(text.contains("/outline.rs"));
                assert!(text.contains("struct    Parser"));
                assert!(text.contains("function  parse"));
                assert!(text.contains("const     VALUE"));
            }
            _ => panic!("outline should return text output"),
        }
    }

    #[test]
    fn outline_supports_kind_filtering_in_json_mode() {
        let dirs = TestDirs::new();
        fs::write(
            dirs.root.join("outline.ts"),
            "class Service {}\nconst answer = 42;\nfunction main() {}\n",
        )
        .expect("outline fixture should be written");
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "outline".to_string(),
            args: vec![
                "outline.ts".to_string(),
                "--kinds".to_string(),
                "class,function".to_string(),
                "--json".to_string(),
            ],
        };
        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("outline should succeed");
        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(value)),
                output_mode,
                ..
            } => {
                assert_eq!(output_mode, OutputMode::Json);
                let rendered = Output::Value(value)
                    .render(OutputMode::Json)
                    .expect("outline value should render")
                    .expect("outline value should produce json");
                assert!(rendered.contains("\"Service\""));
                assert!(rendered.contains("\"main\""));
                assert!(!rendered.contains("\"answer\""));
            }
            _ => panic!("outline should produce structured json output"),
        }
    }
}
