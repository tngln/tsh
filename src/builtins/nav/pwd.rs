use crate::{
    command::{Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature},
    output::Output,
};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(PwdCommand))?;
    Ok(())
}

struct PwdCommand;

impl Command for PwdCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("pwd", "print the current working directory").with_examples(vec![
            "pwd",
            "pwd --json",
            "pwd --xml",
        ])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        Ok(CommandOutcome::Continue(Output::text(format!(
            "{}\n",
            ctx.display_path(ctx.cwd.as_path())
        ))))
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        builtins::test_support::execute_once,
        command::CommandOutcome,
        output::{Output, OutputMode},
        parser::ParsedCommand,
    };

    #[test]
    fn dispatches_pwd_through_the_command_registry() {
        let workspace_root = std::env::current_dir()
            .expect("current directory should be available")
            .canonicalize()
            .expect("current directory should canonicalize");
        let policy = crate::capability::CapabilityPolicy::from_env(workspace_root.clone());
        let mut cwd = policy.workspace_root().to_path_buf();
        let command = ParsedCommand {
            program: "pwd".to_string(),
            args: vec!["--json".to_string()],
        };

        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("pwd should execute successfully");

        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Text(text)),
                output_mode,
                ..
            } => {
                assert_eq!(output_mode, OutputMode::Json);
                assert_eq!(text, "/\n");
            }
            _ => panic!("pwd should execute through the new command registry"),
        }
    }
}
