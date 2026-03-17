# `kill` — 终止后台进程

## Synopsis

```
kill <id:Int> [flags]
```

## Description

终止指定的后台进程。先发送 signal（默认 TERM），等待 grace period 后若未退出则强制 KILL。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `id` | Int | yes | job id |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--signal` | Enum(INT,TERM,KILL) | TERM | 发送的信号 |
| | `--grace` | Duration | 5s | 强制 KILL 前的等待时间 |

## Output

### Text
```
killed job #1 (cargo build) with TERM
```

### JSON
```json
{"job_id": 1, "signal": "TERM", "program": "cargo", "killed": true}
```

### XML
```xml
<result>
  <kill job_id="1" signal="TERM" program="cargo" killed="true"/>
</result>
```

## Examples

```bash
kill 1
kill 1 --signal KILL
kill 2 --grace 10s
```

## Implementation Notes

- Phase 11.1 新增命令
- 实现在 `src/builtins/process.rs`
- Windows 上 signal 映射: TERM→TerminateProcess, KILL→TerminateProcess, INT→GenerateConsoleCtrlEvent
- 从 `JobManager` 获取 pid，发送信号
