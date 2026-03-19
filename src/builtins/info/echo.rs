use crate::{
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, PositionalArg,
    },
    output::Output,
    typed_args::ArgType,
};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(EchoCommand))?;
    Ok(())
}

struct EchoCommand;

impl Command for EchoCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("echo", "print arguments back to the terminal")
            .with_positionals(vec![PositionalArg::remaining(
                "args",
                ArgType::String,
                "text to print",
            )])
            .with_examples(vec!["echo hello world"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let rendered = ctx.args.strings("args").unwrap_or_default().join(" ");
        Ok(CommandOutcome::Continue(Output::text(format!(
            "{rendered}\n"
        ))))
    }
}
