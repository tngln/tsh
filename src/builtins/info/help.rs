use crate::{
    builtins::info::{command_schema_value, render_command_help},
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, FlagArg,
        PositionalArg,
    },
    output::{Output, OutputRecord, OutputValue},
    typed_args::ArgType,
};

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(HelpCommand))?;
    Ok(())
}

struct HelpCommand;

impl Command for HelpCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("help", "show builtin command help")
            .with_positionals(vec![PositionalArg::optional(
                "command",
                ArgType::String,
                "builtin command name",
            )])
            .with_flags(vec![FlagArg::switch(
                "list",
                None,
                "list command names only",
            )])
            .with_examples(vec!["help", "help pwd", "help --list", "help --json"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        if ctx.args.flag_enabled("list") {
            let names = ctx
                .registry
                .signatures()
                .into_iter()
                .map(|signature| signature.name.to_string())
                .collect::<Vec<_>>();
            return Ok(CommandOutcome::Continue(Output::text(format!(
                "{}\n",
                names.join("\n")
            ))));
        }

        if let Some(command_name) = ctx.args.string("command") {
            let command = ctx
                .registry
                .get(command_name)
                .ok_or_else(|| format!("unknown builtin '{command_name}'"))?;
            let signature = command.signature();
            if ctx.output_mode != crate::output::OutputMode::Text {
                let mut root = OutputRecord::new();
                root.insert("command".to_string(), command_schema_value(&signature));
                return Ok(CommandOutcome::Continue(Output::Value(OutputValue::from(
                    root,
                ))));
            }
            return Ok(CommandOutcome::Continue(Output::text(format!(
                "{}\n",
                render_command_help(&signature)
            ))));
        }

        if ctx.output_mode != crate::output::OutputMode::Text {
            let commands = ctx
                .registry
                .signatures()
                .into_iter()
                .map(|signature| command_schema_value(&signature))
                .collect::<Vec<_>>();
            let mut root = OutputRecord::new();
            root.insert("commands".to_string(), OutputValue::from(commands));
            return Ok(CommandOutcome::Continue(Output::Value(OutputValue::from(
                root,
            ))));
        }

        let mut lines = vec!["tsh builtins:".to_string()];
        for signature in ctx.registry.signatures() {
            lines.push(format!(
                "  {:<22} {}",
                signature.name, signature.description
            ));
        }
        lines.push(String::new());
        lines.push("Use 'help <command>' for detailed usage.".to_string());
        lines.push("External commands are denied by default.".to_string());
        lines.push("Use TSH_ALLOW_EXTERNAL=git,cargo,rustc to allow specific tools.".to_string());

        Ok(CommandOutcome::Continue(Output::text(format!(
            "{}\n",
            lines.join("\n")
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
    fn exports_help_schema_in_json_mode() {
        let workspace_root = std::env::current_dir()
            .expect("current directory should be available")
            .canonicalize()
            .expect("current directory should canonicalize");
        let policy = crate::capability::CapabilityPolicy::from_env(workspace_root.clone());
        let mut cwd = policy.workspace_root().to_path_buf();
        let command = ParsedCommand {
            program: "help".to_string(),
            args: vec!["--json".to_string()],
        };

        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("help should execute successfully");

        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(schema)),
                output_mode,
                ..
            } => {
                assert_eq!(output_mode, OutputMode::Json);
                let rendered = Output::Value(schema)
                    .render(OutputMode::Json)
                    .expect("schema should render")
                    .expect("schema should produce json");
                assert!(rendered.contains("\"commands\""));
                assert!(rendered.contains("\"name\": \"pwd\""));
                assert!(rendered.contains("\"flags\""));
            }
            _ => panic!("help should export a structured schema in json mode"),
        }
    }

    #[test]
    fn exports_single_command_help_schema_in_xml_mode() {
        let workspace_root = std::env::current_dir()
            .expect("current directory should be available")
            .canonicalize()
            .expect("current directory should canonicalize");
        let policy = crate::capability::CapabilityPolicy::from_env(workspace_root.clone());
        let mut cwd = policy.workspace_root().to_path_buf();
        let command = ParsedCommand {
            program: "help".to_string(),
            args: vec!["pwd".to_string(), "--xml".to_string()],
        };

        let outcome = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect("help should execute successfully");

        match outcome {
            crate::builtins::BuiltinOutcome::Executed {
                outcome: CommandOutcome::Continue(Output::Value(schema)),
                output_mode,
                ..
            } => {
                assert_eq!(output_mode, OutputMode::Xml);
                let rendered = Output::Value(schema)
                    .render(OutputMode::Xml)
                    .expect("schema should render")
                    .expect("schema should produce xml");
                assert!(rendered.contains("<command>"));
                assert!(rendered.contains("<name>pwd</name>"));
            }
            _ => panic!("help should export a single command schema in xml mode"),
        }
    }
}
