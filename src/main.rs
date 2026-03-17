mod builtins;
mod capability;
mod parser;
mod shell;

use capability::CapabilityPolicy;
use shell::Shell;
use std::{env, process::ExitCode};

fn main() -> ExitCode {
    let workspace_root = match env::current_dir().and_then(|path| path.canonicalize()) {
        Ok(path) => path,
        Err(error) => {
            eprintln!("fatal: failed to resolve workspace root: {error}");
            return ExitCode::from(1);
        }
    };

    let policy = CapabilityPolicy::from_env(workspace_root.clone());
    let mut shell = Shell::new(workspace_root, policy);

    match shell.run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("fatal: {error}");
            ExitCode::from(1)
        }
    }
}
