use crate::{
    audit::AuditLogger,
    capability::{CapabilityPolicy, display_path},
    diagnostics::DiagnosticsStore,
    edit_state::EditState,
    history::HistoryStore,
    job_manager::JobManager,
    output::{Output, OutputMode},
    typed_args::{ArgType, ParsedArgs},
};
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PositionalArg {
    pub name: &'static str,
    pub kind: ArgType,
    pub required: bool,
    pub variadic: bool,
    pub description: &'static str,
}

impl PositionalArg {
    pub fn required(name: &'static str, kind: ArgType, description: &'static str) -> Self {
        Self {
            name,
            kind,
            required: true,
            variadic: false,
            description,
        }
    }

    pub fn optional(name: &'static str, kind: ArgType, description: &'static str) -> Self {
        Self {
            name,
            kind,
            required: false,
            variadic: false,
            description,
        }
    }

    pub fn remaining(name: &'static str, kind: ArgType, description: &'static str) -> Self {
        Self {
            name,
            kind,
            required: false,
            variadic: true,
            description,
        }
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlagKind {
    Switch,
    Value(ArgType),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagArg {
    pub long: &'static str,
    pub short: Option<char>,
    pub kind: FlagKind,
    pub description: &'static str,
}

impl FlagArg {
    pub fn switch(long: &'static str, short: Option<char>, description: &'static str) -> Self {
        Self {
            long,
            short,
            kind: FlagKind::Switch,
            description,
        }
    }

    #[allow(dead_code)]
    pub fn value(
        long: &'static str,
        short: Option<char>,
        kind: ArgType,
        description: &'static str,
    ) -> Self {
        Self {
            long,
            short,
            kind: FlagKind::Value(kind),
            description,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSignature {
    pub name: &'static str,
    pub description: &'static str,
    pub positionals: Vec<PositionalArg>,
    pub flags: Vec<FlagArg>,
    pub examples: Vec<&'static str>,
}

impl CommandSignature {
    pub fn new(name: &'static str, description: &'static str) -> Self {
        Self {
            name,
            description,
            positionals: Vec::new(),
            flags: Vec::new(),
            examples: Vec::new(),
        }
    }

    pub fn with_positionals(mut self, positionals: Vec<PositionalArg>) -> Self {
        self.positionals = positionals;
        self
    }

    pub fn with_flags(mut self, flags: Vec<FlagArg>) -> Self {
        self.flags = flags;
        self
    }

    pub fn with_examples(mut self, examples: Vec<&'static str>) -> Self {
        self.examples = examples;
        self
    }
}

pub struct CommandContext<'a> {
    pub cwd: &'a mut PathBuf,
    pub policy: &'a CapabilityPolicy,
    pub registry: &'a CommandRegistry,
    pub edit_state: &'a mut EditState,
    pub env_vars: &'a mut HashMap<String, String>,
    pub history: &'a mut HistoryStore,
    pub jobs: &'a mut JobManager,
    pub audit: &'a mut AuditLogger,
    pub diagnostics: &'a mut DiagnosticsStore,
    pub exit_status: i32,
    pub stdin: Option<&'a str>,
    pub output_mode: OutputMode,
    pub args: ParsedArgs,
}

impl<'a> CommandContext<'a> {
    pub fn display_path(&self, path: &Path) -> String {
        match path.strip_prefix(self.policy.workspace_root()) {
            Ok(relative) if relative.as_os_str().is_empty() => "/".to_string(),
            Ok(relative) => format!("/{}", relative.to_string_lossy().replace('\\', "/")),
            Err(_) => display_path(path),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandOutcome {
    Continue(Output),
    Exit(Output),
}

pub type CommandResult = Result<CommandOutcome, String>;

pub trait Command {
    fn signature(&self) -> CommandSignature;
    fn run(&self, ctx: &mut CommandContext<'_>) -> CommandResult;
}

#[derive(Default)]
pub struct CommandRegistry {
    commands: BTreeMap<String, Box<dyn Command>>,
}

impl CommandRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, command: Box<dyn Command>) -> Result<(), String> {
        let signature = command.signature();
        let key = signature.name.to_ascii_lowercase();

        if self.commands.contains_key(&key) {
            return Err(format!(
                "command '{}' is already registered",
                signature.name
            ));
        }

        self.commands.insert(key, command);
        Ok(())
    }

    pub fn get(&self, name: &str) -> Option<&dyn Command> {
        self.commands
            .get(&name.to_ascii_lowercase())
            .map(|command| command.as_ref())
    }

    pub fn signatures(&self) -> Vec<CommandSignature> {
        let mut signatures = self
            .commands
            .values()
            .map(|command| command.signature())
            .collect::<Vec<_>>();
        signatures.sort_by_key(|signature| signature.name);
        signatures
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Command, CommandContext, CommandOutcome, CommandRegistry, CommandResult, CommandSignature,
    };
    use crate::{
        audit::AuditLogger,
        capability::CapabilityPolicy,
        diagnostics::DiagnosticsStore,
        edit_state::EditState,
        history::HistoryStore,
        job_manager::JobManager,
        output::{Output, OutputMode},
        typed_args::ParsedArgs,
    };
    use std::collections::HashMap;

    struct DummyCommand(&'static str);

    impl Command for DummyCommand {
        fn signature(&self) -> CommandSignature {
            CommandSignature::new(self.0, "dummy command")
        }

        fn run(&self, _ctx: &mut CommandContext<'_>) -> CommandResult {
            Ok(CommandOutcome::Continue(Output::text("ok\n")))
        }
    }

    #[test]
    fn rejects_duplicate_command_registration() {
        let mut registry = CommandRegistry::new();
        registry
            .register(Box::new(DummyCommand("pwd")))
            .expect("first registration should succeed");

        let error = registry
            .register(Box::new(DummyCommand("pwd")))
            .expect_err("duplicate registration should fail");

        assert!(error.contains("already registered"));
    }

    #[test]
    fn dispatches_registered_commands() {
        let mut registry = CommandRegistry::new();
        registry
            .register(Box::new(DummyCommand("pwd")))
            .expect("registration should succeed");

        let command = registry.get("pwd").expect("command should be registered");
        let workspace_root = std::env::current_dir()
            .expect("current directory should be available")
            .canonicalize()
            .expect("current directory should canonicalize");
        let policy = CapabilityPolicy::from_env(workspace_root.clone());
        let mut cwd = workspace_root;
        let mut ctx = CommandContext {
            cwd: &mut cwd,
            policy: &policy,
            registry: &registry,
            edit_state: &mut EditState::new(),
            env_vars: &mut HashMap::new(),
            history: &mut HistoryStore::new(),
            jobs: &mut JobManager::new(),
            audit: &mut AuditLogger::new(policy.workspace_root()),
            diagnostics: &mut DiagnosticsStore::new(),
            exit_status: 0,
            stdin: None,
            output_mode: OutputMode::Text,
            args: ParsedArgs::default(),
        };

        let outcome = command.run(&mut ctx).expect("command should run");
        assert_eq!(outcome, CommandOutcome::Continue(Output::text("ok\n")));
    }
}
