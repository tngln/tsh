# tsh

`tsh` is a restricted shell written in Rust for AI coding agents. The initial goal is to provide a predictable command-line environment on Windows without letting the agent roam outside the workspace root or invoke arbitrary tools by default.

## Current scope

- Workspace-rooted shell session.
- Built-in file navigation and inspection commands.
- Explicit allowlist for external tools.
- Windows-friendly defaults while keeping the code portable.

## Capability model

The shell starts in the current directory and treats it as the workspace root.

- `cd`, `ls`, `cat`, and `read` only operate on paths that resolve inside the workspace root.
- External commands are denied by default.
- To allow specific tools, set `TSH_ALLOW_EXTERNAL` before launching `tsh`.

Example:

```powershell
$env:TSH_ALLOW_EXTERNAL = "git,cargo,rustc"
cargo run
```

## Built-in commands

- `pwd`
- `cd <path>`
- `ls [path]`
- `cat <path>`
- `read <path> [start_line] [end_line]`
- `which <command>`
- `inspect`
- `echo [args..]`
- `help`
- `exit`

## Why this shape

General-purpose shells assume a human operator. AI agents need something narrower:

- Stable built-ins for file inspection even on Windows.
- A clear permission boundary that can be reasoned about in code.
- A place to add agent-specific primitives later, such as structured file reads, diffs, search, or task wrappers.

## Next additions

- Structured command output modes for agents.
- Safer wrappers around common developer tools.
- Configurable per-command policies.
- Search and diff built-ins tailored to coding workflows.