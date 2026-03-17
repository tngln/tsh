# `wait` — 等待后台进程完成

## Synopsis

```
wait <id:Int> [flags]
```

## Description

阻塞等待指定后台进程完成，返回其输出和退出码。如果进程已完成，立即返回结果。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `id` | Int | yes | job id（由 `spawn` 返回） |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--timeout` | Duration | 5m | 等待超时时间 |

## Output

### Text
```
job #1 (cargo build) finished (exit 0, 5.0s)
   Compiling tsh v0.1.0
   Finished dev [unoptimized + debuginfo] target(s) in 4.98s
```

### JSON
```json
{
  "job_id": 1,
  "exit_code": 0,
  "stdout": "   Compiling tsh v0.1.0\n   Finished dev...\n",
  "stderr": "",
  "duration_ms": 5000,
  "timed_out": false
}
```

### XML
```xml
<result>
  <job id="1" exit_code="0" duration_ms="5000" timed_out="false">
    <stdout>   Compiling tsh v0.1.0...</stdout>
    <stderr></stderr>
  </job>
</result>
```

## Error Cases

```
error: job #99 not found
```

```
error: wait timed out for job #1 (cargo build)
  timeout: 5m
  hint: use 'kill 1' to terminate, or 'wait 1 --timeout 10m' to wait longer
```

## Examples

```bash
spawn cargo build --tag build
# ... do other work ...
wait 1
wait 1 --timeout 10m
wait 1 --json
```

## Implementation Notes

- Phase 11.1 新增命令
- 实现在 `src/builtins/process.rs`
- 从 `JobManager` 获取 job handle，阻塞等待
