mod diagnostics;
mod edit;
mod fs;
mod info;
mod nav;
mod proc_compose;
mod proc_info;
mod process;
mod search;
mod text;

#[cfg(test)]
pub(crate) mod test_support;

use crate::{
    audit::AuditLogger,
    capability::CapabilityPolicy,
    command::{CommandContext, CommandOutcome, CommandRegistry},
    diagnostics::DiagnosticsStore,
    edit_state::EditState,
    history::HistoryStore,
    job_manager::JobManager,
    output::OutputMode,
    parser::ParsedCommand,
    typed_args,
};
use std::{collections::HashMap, path::PathBuf};

#[derive(Debug)]
pub enum BuiltinOutcome {
    Executed {
        outcome: CommandOutcome,
        output_mode: OutputMode,
        exit_status: i32,
    },
    Unhandled,
}

pub fn execute(
    command: &ParsedCommand,
    cwd: &mut PathBuf,
    policy: &CapabilityPolicy,
    default_output_mode: OutputMode,
    edit_state: &mut EditState,
    env_vars: &mut HashMap<String, String>,
    history: &mut HistoryStore,
    jobs: &mut JobManager,
    audit: &mut AuditLogger,
    diagnostics: &mut DiagnosticsStore,
) -> Result<BuiltinOutcome, String> {
    execute_with_stdin(
        command,
        cwd,
        policy,
        default_output_mode,
        edit_state,
        env_vars,
        history,
        jobs,
        audit,
        diagnostics,
        None,
    )
}

pub(crate) fn execute_with_stdin(
    command: &ParsedCommand,
    cwd: &mut PathBuf,
    policy: &CapabilityPolicy,
    default_output_mode: OutputMode,
    edit_state: &mut EditState,
    env_vars: &mut HashMap<String, String>,
    history: &mut HistoryStore,
    jobs: &mut JobManager,
    audit: &mut AuditLogger,
    diagnostics: &mut DiagnosticsStore,
    stdin: Option<&str>,
) -> Result<BuiltinOutcome, String> {
    let registry = registry()?;
    let Some(builtin) = registry.get(&command.program) else {
        return Ok(BuiltinOutcome::Unhandled);
    };

    let signature = builtin.signature();
    let (args, output_override) = crate::parser::extract_output_mode(&command.args)?;
    let parsed_args = typed_args::parse(&signature, &args)?;
    let output_mode = output_override.unwrap_or(default_output_mode);
    let mut ctx = CommandContext {
        cwd,
        policy,
        registry: &registry,
        edit_state,
        env_vars,
        history,
        jobs,
        audit,
        diagnostics,
        exit_status: 0,
        stdin,
        output_mode,
        args: parsed_args,
    };
    let _ = (ctx.stdin, ctx.output_mode);

    Ok(BuiltinOutcome::Executed {
        outcome: builtin.run(&mut ctx)?,
        output_mode,
        exit_status: ctx.exit_status,
    })
}

pub(crate) fn registry() -> Result<CommandRegistry, String> {
    let mut registry = CommandRegistry::new();
    nav::register(&mut registry)?;
    fs::register(&mut registry)?;
    edit::register(&mut registry)?;
    search::register(&mut registry)?;
    text::register(&mut registry)?;
    process::register(&mut registry)?;
    proc_compose::register(&mut registry)?;
    proc_info::register(&mut registry)?;
    diagnostics::register(&mut registry)?;
    info::register(&mut registry)?;
    Ok(registry)
}
