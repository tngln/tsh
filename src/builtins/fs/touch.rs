use crate::{
    builtins::fs::ensure_parent_directory,
    command::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandSignature, PositionalArg,
    },
    output::{Output, OutputRecord, OutputValue},
    typed_args::ArgType,
};
use std::fs;

pub(super) fn register(registry: &mut CommandRegistry) -> Result<(), String> {
    registry.register(Box::new(TouchCommand))?;
    Ok(())
}

struct TouchCommand;

impl Command for TouchCommand {
    fn signature(&self) -> CommandSignature {
        CommandSignature::new("touch", "create an empty file")
            .with_positionals(vec![PositionalArg::required(
                "path",
                ArgType::Path,
                "file to create",
            )])
            .with_examples(vec!["touch src/new_module.rs"])
    }

    fn run(&self, ctx: &mut CommandContext<'_>) -> Result<CommandOutcome, String> {
        let raw = ctx
            .args
            .string("path")
            .expect("typed arguments guarantee required path");
        let path = ctx
            .policy
            .resolve_path_for_write(ctx.cwd.as_path(), Some(raw))?;
        let display_path = ctx.display_path(&path);
        let created = !path.exists();
        ensure_parent_directory(&path, &display_path)?;
        if created {
            fs::write(&path, [])
                .map_err(|error| format!("failed to create '{display_path}': {error}"))?;
        } else {
            let data = fs::read(&path)
                .map_err(|error| format!("failed to read '{display_path}': {error}"))?;
            fs::write(&path, data)
                .map_err(|error| format!("failed to touch '{display_path}': {error}"))?;
        }

        match ctx.output_mode {
            crate::output::OutputMode::Text => Ok(CommandOutcome::Continue(Output::text(format!(
                "touched {display_path}\n"
            )))),
            crate::output::OutputMode::Json | crate::output::OutputMode::Xml => {
                let mut root = OutputRecord::new();
                root.insert("path".to_string(), OutputValue::from(display_path));
                root.insert("created".to_string(), OutputValue::from(created));
                Ok(CommandOutcome::Continue(Output::Value(OutputValue::from(
                    root,
                ))))
            }
        }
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
    fn touch_creates_missing_files_and_parent_directories() {
        let dirs = TestDirs::new();
        let policy = crate::capability::CapabilityPolicy::from_env(canonical(&dirs.root));
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "touch".to_string(),
            args: vec!["src/new_module.rs".to_string()],
        };

        execute_once(&command, &mut cwd, &policy, OutputMode::Text).expect("touch should succeed");

        assert!(dirs.root.join("src").join("new_module.rs").is_file());
    }

    #[test]
    fn touch_respects_read_only_policy_rules() {
        let dirs = TestDirs::new();
        fs::write(
            dirs.root.join(".tsh-policy.toml"),
            "[paths]\nread_only = [\"readonly.txt\"]\n",
        )
        .expect("policy file should be written");
        let policy =
            crate::capability::CapabilityPolicy::load(canonical(&dirs.root)).expect("policy");
        let mut cwd = canonical(&dirs.root);
        let command = ParsedCommand {
            program: "touch".to_string(),
            args: vec!["readonly.txt".to_string()],
        };

        let error = execute_once(&command, &mut cwd, &policy, OutputMode::Text)
            .expect_err("touch should honor read-only rules");

        assert!(error.contains("read-only"));
    }
}
