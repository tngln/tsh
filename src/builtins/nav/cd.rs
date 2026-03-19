use crate::{
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, PositionalArg,
    },
    output::Output,
    typed_args::ArgType,
};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(CdCommand))?;
    Ok(())
}

struct CdCommand;

impl Command for CdCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("cd", "change directory within the workspace root")
            .with_positionals(vec![PositionalArg::required(
                "path",
                ArgType::Path,
                "target directory",
            )])
            .with_examples(vec!["cd src"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let target = ctx
            .args
            .string("path")
            .expect("typed arguments guarantee required path");
        *ctx.cwd = ctx
            .policy
            .resolve_existing_path(ctx.cwd.as_path(), Some(target))?;
        Ok(CommandOutcome::Continue(Output::Nothing))
    }
}
