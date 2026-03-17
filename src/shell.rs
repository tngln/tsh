use crate::{
    builtins::{self, BuiltinOutcome},
    capability::{CapabilityPolicy, display_path},
    command::CommandOutcome,
    edit_state::EditState,
    output::{Output, OutputMode},
    parser::{self, ParsedCommand},
};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};

pub struct Shell {
    cwd: PathBuf,
    policy: CapabilityPolicy,
    default_output_mode: OutputMode,
    edit_state: EditState,
}

impl Shell {
    pub fn new(_workspace_root: PathBuf, policy: CapabilityPolicy) -> Result<Self, String> {
        Ok(Self {
            cwd: policy.workspace_root().to_path_buf(),
            policy,
            default_output_mode: OutputMode::from_env()?,
            edit_state: EditState::new(),
        })
    }

    pub fn run(&mut self) -> Result<(), String> {
        println!(
            "tsh: restricted shell rooted at {}",
            display_path(self.policy.workspace_root())
        );
        println!("tsh: use 'help' to list builtins and policy controls");

        let stdin = io::stdin();

        loop {
            print!("tsh:{}> ", self.display_path(&self.cwd));
            io::stdout()
                .flush()
                .map_err(|error| format!("failed to flush stdout: {error}"))?;

            let mut line = String::new();
            let bytes_read = stdin
                .read_line(&mut line)
                .map_err(|error| format!("failed to read line: {error}"))?;

            if bytes_read == 0 {
                println!();
                break;
            }

            let line = line.trim();
            let Some(command) = parser::parse_line(line)? else {
                continue;
            };

            match self.execute(command) {
                Ok(true) => {}
                Ok(false) => break,
                Err(error) => eprintln!("error: {error}"),
            }
        }

        Ok(())
    }

    fn execute(&mut self, command: ParsedCommand) -> Result<bool, String> {
        match builtins::execute(
            &command,
            &mut self.cwd,
            &self.policy,
            self.default_output_mode,
            &mut self.edit_state,
        )? {
            BuiltinOutcome::Executed {
                outcome,
                output_mode,
            } => match outcome {
                CommandOutcome::Continue(output) => {
                    self.render_output(output, output_mode)?;
                    Ok(true)
                }
                CommandOutcome::Exit(output) => {
                    self.render_output(output, output_mode)?;
                    Ok(false)
                }
            },
            BuiltinOutcome::Unhandled => {
                self.execute_external(command)?;
                Ok(true)
            }
        }
    }

    fn execute_external(&self, command: ParsedCommand) -> Result<(), String> {
        if !self.policy.command_allowed(&command.program) {
            return Err(format!(
                "external command '{}' is blocked by policy; set TSH_ALLOW_EXTERNAL to opt in",
                command.program
            ));
        }

        let status = Command::new(&command.program)
            .args(&command.args)
            .current_dir(&self.cwd)
            .status()
            .map_err(|error| format!("failed to run '{}': {error}", command.program))?;

        if !status.success() {
            eprintln!("process exited with status {status}");
        }

        Ok(())
    }

    fn display_path(&self, path: &Path) -> String {
        match path.strip_prefix(self.policy.workspace_root()) {
            Ok(relative) if relative.as_os_str().is_empty() => "/".to_string(),
            Ok(relative) => format!("/{}", relative.to_string_lossy().replace('\\', "/")),
            Err(_) => display_path(path),
        }
    }

    fn render_output(&self, output: Output, output_mode: OutputMode) -> Result<(), String> {
        if let Some(rendered) = output.render(output_mode)? {
            print!("{rendered}");
        }

        Ok(())
    }
}
