mod audit;
mod builtins;
mod capability;
mod command;
mod diagnostics;
mod edit_state;
mod glob;
mod history;
mod job_manager;
mod output;
mod parser;
mod policy;
mod process;
mod shell;
mod text_io;
mod typed_args;

use capability::CapabilityPolicy;
use shell::Shell;
use std::{env, io::Read, process::ExitCode};

fn main() -> ExitCode {
    let workspace_root = match env::current_dir().and_then(|path| path.canonicalize()) {
        Ok(path) => path,
        Err(error) => {
            eprintln!("fatal: failed to resolve workspace root: {error}");
            return ExitCode::from(1);
        }
    };

    let policy = match CapabilityPolicy::load(workspace_root.clone()) {
        Ok(policy) => policy,
        Err(error) => {
            eprintln!("fatal: {error}");
            return ExitCode::from(1);
        }
    };
    let mut shell = match Shell::new(workspace_root, policy) {
        Ok(shell) => shell,
        Err(error) => {
            eprintln!("fatal: {error}");
            return ExitCode::from(1);
        }
    };

    let args = env::args().skip(1).collect::<Vec<_>>();
    let outcome = match args.as_slice() {
        [] => shell.run().map(|()| 0),
        [flag, command] if flag == "-c" => shell.run_command(command),
        [flag, path] if flag == "--batch" => {
            let bytes = match std::fs::read(path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    eprintln!("fatal: failed to read '{path}': {error}");
                    return ExitCode::from(1);
                }
            };
            let script = match String::from_utf8(bytes) {
                Ok(script) => script,
                Err(error) => {
                    eprintln!("fatal: batch file '{path}' is not valid UTF-8: {error}");
                    return ExitCode::from(1);
                }
            };
            shell.run_batch(&script)
        }
        [flag] if flag == "--stdin" => {
            let mut buffer = String::new();
            if let Err(error) = std::io::stdin().read_to_string(&mut buffer) {
                eprintln!("fatal: failed to read commands from stdin: {error}");
                return ExitCode::from(1);
            }
            shell.run_batch(&buffer)
        }
        _ => {
            eprintln!(
                "fatal: unsupported arguments; use no args, '-c <command>', '--batch <file>', or '--stdin'"
            );
            return ExitCode::from(1);
        }
    };

    match outcome {
        Ok(status) if status == 0 => ExitCode::SUCCESS,
        Ok(status) => ExitCode::from(status as u8),
        Err(error) => {
            eprintln!("fatal: {error}");
            ExitCode::from(1)
        }
    }
}
