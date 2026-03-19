use crate::{
    capability::display_path,
    command::{Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature},
    output::Output,
};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(InspectCommand))?;
    Ok(())
}

struct InspectCommand;

impl Command for InspectCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("inspect", "print workspace and capability information")
            .with_examples(vec!["inspect"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let mut lines = vec![
            format!(
                "workspace_root = {}",
                display_path(ctx.policy.workspace_root())
            ),
            format!("cwd            = {}", ctx.display_path(ctx.cwd.as_path())),
        ];

        if ctx.policy.allowed_external_commands().is_empty() {
            lines.push("external       = disabled".to_string());
        } else {
            let commands = ctx
                .policy
                .allowed_external_commands()
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            lines.push(format!("external       = {commands}"));
        }

        Ok(CommandOutcome::Continue(Output::text(format!(
            "{}\n",
            lines.join("\n")
        ))))
    }
}
