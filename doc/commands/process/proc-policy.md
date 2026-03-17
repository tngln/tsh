# `proc-policy` — 显示进程策略

## Synopsis

```
proc-policy
```

## Description

显示当前 `.tsh-policy.toml` 中与外部进程相关的策略配置：允许/禁止的程序清单、子命令限制、资源限额。

AI Agent 可在执行外部命令前查询，避免权限错误。

## Arguments

无。

## Flags

无（仅全局 `--json`/`--xml`）。

## Output

### Text
```
External Process Policy:

  Allowed programs:
    cargo   [build, check, test, clippy, fmt, run]
    git     [status, log, diff, show, branch, add, commit]
    rustc   [*]
    npm     [*]

  Denied patterns:
    git push --force
    git reset --hard
    git clean -fd

  Limits:
    run_timeout:       30s
    spawn_timeout:     5m
    max_output_size:   100MB
    max_concurrent:    8
    max_pipeline_depth: 16
```

### JSON
```json
{
  "allowed": {
    "cargo": {"subcommands": ["build", "check", "test", "clippy", "fmt", "run"]},
    "git": {"subcommands": ["status", "log", "diff", "show", "branch", "add", "commit"]},
    "rustc": {"subcommands": "*"},
    "npm": {"subcommands": "*"}
  },
  "denied": ["git push --force", "git reset --hard", "git clean -fd"],
  "limits": {
    "run_timeout": "30s",
    "spawn_timeout": "5m",
    "max_output_size": "100MB",
    "max_concurrent": 8,
    "max_pipeline_depth": 16
  }
}
```

### XML
```xml
<result>
  <policy>
    <allowed>
      <program name="cargo">
        <subcommand>build</subcommand>
        <subcommand>check</subcommand>
      </program>
      <program name="git">
        <subcommand>status</subcommand>
        <subcommand>log</subcommand>
      </program>
    </allowed>
    <limits run_timeout="30s" spawn_timeout="5m" max_output_size="100MB" max_concurrent="8"/>
  </policy>
</result>
```

## Examples

```bash
proc-policy
proc-policy --json
```

## Implementation Notes

- Phase 11.3 新增命令
- 实现在 `src/builtins/proc_info.rs`
- 读取 `Policy` 结构体中的 external 配置
- 纯只读操作，不修改任何状态
