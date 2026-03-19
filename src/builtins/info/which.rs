use crate::{
    builtins::info::which_output,
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, PositionalArg,
    },
    output::Output,
    typed_args::ArgType,
};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(WhichCommand))?;
    Ok(())
}

struct WhichCommand;

impl Command for WhichCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new(
            "which",
            "show whether a command is builtin, allowed, or blocked",
        )
        .with_positionals(vec![PositionalArg::required(
            "command",
            ArgType::String,
            "command name",
        )])
        .with_examples(vec!["which pwd", "which cargo"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let command = ctx
            .args
            .string("command")
            .expect("typed arguments guarantee required command name");
        Ok(CommandOutcome::Continue(Output::text(format!(
            "{}\n",
            which_output(command, ctx.registry, ctx.policy)
        ))))
    }
}
