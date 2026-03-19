use crate::{capability::CapabilityPolicy, policy::parse_duration_str};
use std::{
    collections::HashMap,
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, SystemTime},
};

#[derive(Debug, Clone)]
pub struct ProcessRequest {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env_overrides: HashMap<String, String>,
    pub timeout: Duration,
    pub stdin: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ProcessResult {
    pub program: String,
    pub args: Vec<String>,
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u128,
    pub timed_out: bool,
    pub killed: bool,
    pub status_label: String,
}

pub fn run_process(
    policy: &CapabilityPolicy,
    session_env: &HashMap<String, String>,
    request: ProcessRequest,
) -> Result<ProcessResult, String> {
    let started_at = SystemTime::now();
    let mut child = spawn_process(policy, session_env, &request)?;
    if let Some(stdin) = &request.stdin
        && let Some(mut handle) = child.stdin.take()
    {
        handle
            .write_all(stdin.as_bytes())
            .map_err(|error| format!("failed to write stdin to '{}': {error}", request.program))?;
    }

    collect_child_result(
        child,
        request,
        started_at,
        policy.limits().max_output_size,
        false,
    )
}

pub fn parse_timeout_arg(
    raw: Option<&str>,
    default: Duration,
    field_name: &str,
) -> Result<Duration, String> {
    match raw {
        Some(value) => parse_duration_str(value).map_err(|error| format!("{field_name}: {error}")),
        None => Ok(default),
    }
}

pub fn parse_env_overrides(values: &[&str]) -> Result<HashMap<String, String>, String> {
    let mut env = HashMap::new();
    for value in values {
        let (key, val) = value
            .split_once('=')
            .ok_or_else(|| format!("environment override '{value}' must use KEY=VALUE"))?;
        env.insert(key.to_string(), val.to_string());
    }
    Ok(env)
}

pub fn spawn_process(
    policy: &CapabilityPolicy,
    session_env: &HashMap<String, String>,
    request: &ProcessRequest,
) -> Result<Child, String> {
    let program_name = normalize_program_name(&request.program);
    policy.check_external_command(&program_name, &request.args)?;
    let cwd = policy.resolve_existing_path(&request.cwd, None)?;

    let mut command =
        if request.program.contains(std::path::MAIN_SEPARATOR) || request.program.contains('/') {
            let program_path = policy.resolve_existing_path(&cwd, Some(&request.program))?;
            Command::new(program_path)
        } else {
            Command::new(&request.program)
        };

    command
        .args(&request.args)
        .current_dir(&cwd)
        .env_clear()
        .envs(session_env)
        .envs(&request.env_overrides)
        .stdin(if request.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    command
        .spawn()
        .map_err(|error| format!("failed to run '{}': {error}", request.program))
}

pub fn collect_child_result(
    mut child: Child,
    request: ProcessRequest,
    started_at: SystemTime,
    max_output_size: u64,
    killed: bool,
) -> Result<ProcessResult, String> {
    let mut timed_out = false;

    loop {
        if let Some(_status) = child
            .try_wait()
            .map_err(|error| format!("failed to poll '{}': {error}", request.program))?
        {
            break;
        }

        if started_at.elapsed().unwrap_or_default() >= request.timeout {
            timed_out = true;
            let _ = child.kill();
            break;
        }

        thread::sleep(Duration::from_millis(10));
    }

    let output = child
        .wait_with_output()
        .map_err(|error| format!("failed to capture '{}': {error}", request.program))?;
    let stdout = truncate_output(output.stdout, max_output_size);
    let stderr = truncate_output(output.stderr, max_output_size);
    let duration_ms = started_at.elapsed().unwrap_or_default().as_millis();
    let exit_code = output.status.code().unwrap_or(1);
    let status_label = if timed_out {
        "timeout".to_string()
    } else if killed {
        "killed".to_string()
    } else if exit_code == 0 {
        "ok".to_string()
    } else {
        "fail".to_string()
    };

    Ok(ProcessResult {
        program: request.program,
        args: request.args,
        exit_code,
        stdout,
        stderr,
        duration_ms,
        timed_out,
        killed,
        status_label,
    })
}

fn truncate_output(bytes: Vec<u8>, max_output_size: u64) -> String {
    let mut text = String::from_utf8_lossy(&bytes).to_string();
    if text.len() as u64 > max_output_size {
        text.truncate(max_output_size as usize);
    }
    text
}

pub fn normalize_program_name(program: &str) -> String {
    Path::new(program)
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or(program)
        .to_ascii_lowercase()
}
