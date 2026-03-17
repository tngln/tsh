# `run` — 同步执行外部命令

## Synopsis

```
run <program:String> [args:String...] [flags]
```

## Description

同步执行一个外部命令，阻塞直到命令完成或超时。这是 AI Agent 调用外部工具（编译器、测试框架等）的主要方式。

执行前先检查 `.tsh-policy.toml` 的 `[external]` 允许列表。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `program` | String | yes | 程序名（在 PATH 中搜索）或工作区内路径 |
| `args` | String... | no | 传给程序的参数 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--timeout` | Duration | 30s | 超时时间，超时后 SIGTERM → grace → SIGKILL |
| | `--env` | String | | 额外环境变量，格式 `KEY=VAL`，可重复 |
| | `--cwd` | Path | . | 工作目录 |
| | `--stdin` | String | | 发送给进程的 stdin 内容 |

## Output

### Text
```
cargo build finished (exit 0, 1.234s)
   Compiling tsh v0.1.0
   Finished dev [unoptimized + debuginfo] target(s) in 1.23s
```

### Text（超时）
```
cargo test timed out after 30s (killed)
[partial stdout]
running 5 tests...
```

### JSON
```json
{
  "exit_code": 0,
  "stdout": "   Compiling tsh v0.1.0\n   Finished dev...\n",
  "stderr": "",
  "duration_ms": 1234,
  "timed_out": false
}
```

### XML
```xml
<result>
  <process exit_code="0" duration_ms="1234" timed_out="false">
    <stdout>   Compiling tsh v0.1.0
   Finished dev...</stdout>
    <stderr></stderr>
  </process>
</result>
```

## Error Cases

```
error: program not allowed by policy
  program: rm
  hint: add 'rm' to [external].allow in .tsh-policy.toml
```

```
error: run timed out
  program: cargo test
  timeout: 30s
  action: process killed
```

## Examples

```bash
run cargo build
run cargo test --timeout 5m
run rustfmt src/main.rs
run python script.py --env PYTHONPATH=./lib
run cargo check --cwd src/ --json
```

## Implementation Notes

- Phase 11.1 新增命令
- 实现在 `src/builtins/process.rs`
- 核心逻辑在 `src/process.rs`
- 超时: spawn 子进程 + 定时器线程，超时先 SIGTERM，grace period (5s) 后 SIGKILL
- stdout/stderr 分别捕获，受 `max_output_size` (100MB) 限制
- 所有执行写入审计日志
- 策略检查: program 必须在 `[external].allow`，args 不可在 `[external.program].deny` 中
