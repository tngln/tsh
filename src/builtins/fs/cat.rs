use crate::{
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, PositionalArg,
    },
    output::Output,
    text_io,
    typed_args::ArgType,
};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(CatCommand))?;
    Ok(())
}

struct CatCommand;

impl Command for CatCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("cat", "print a file as UTF-8 text")
            .with_positionals(vec![PositionalArg::required(
                "path",
                ArgType::Path,
                "target file",
            )])
            .with_examples(vec!["cat README.md"])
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

        Ok(CommandOutcome::Continue(Output::text(content)))
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        builtins::test_support::{TestDirs, canonical, execute_once},
        output::OutputMode,
        parser::ParsedCommand,
    };
    use std::fs;

    #[test]
    fn rejects_non_utf8_files_in_cat() {
        let dirs = TestDirs::new();
        let path = dirs.root.join("invalid.txt");
        fs::write(&path, [0x66_u8, 0x6f, 0x80]).expect("invalid fixture should be written");

        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "cat".to_string(),
            args: vec!["invalid.txt".to_string()],
        };

        let error = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect_err("non-utf8 file should be rejected");

        assert!(error.contains("InvalidEncoding"));
        assert!(error.contains("offset: 2"));
        assert!(error.contains("invalid.txt"));
    }
}
