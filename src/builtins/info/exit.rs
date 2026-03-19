use crate::{
    command::{Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature},
    output::Output,
};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(ExitCommand))?;
    Ok(())
}

struct ExitCommand;

impl Command for ExitCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("exit", "leave the shell").with_examples(vec!["exit"])
    }

    fn run(&self, _ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        Ok(CommandOutcome::Exit(Output::Nothing))
    }
}
