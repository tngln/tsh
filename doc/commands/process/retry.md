# `retry` — 带重试执行命令

## Synopsis

```
retry <program:String> [args:String...] [flags]
```

## Description

执行外部命令，遇到非零退出码时自动重试。适合不稳定的测试或网络操作。

默认不重试（`--attempts 1`），必须显式指定重试次数。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `program` | String | yes | 程序名 |
| `args` | String... | no | 程序参数 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-n` | `--attempts` | Int | 1 | 最大执行次数（含首次） |
| | `--delay` | Duration | 1s | 重试间隔 |
| | `--backoff` | Enum(linear,exp) | linear | 退避策略 |
| | `--timeout` | Duration | 30s | 每次执行的超时时间 |

## Output

### Text（成功）
```
cargo test succeeded on attempt 2/3 (total 4.5s)
[stdout from final attempt]
```

### Text（全部失败）
```
cargo test failed after 3 attempts (total 9.5s)
[stdout from last attempt]
```

### JSON
```json
{
  "program": "cargo",
  "args": ["test"],
  "attempts": 3,
  "succeeded": true,
  "successful_attempt": 2,
  "exit_code": 0,
  "stdout": "...",
  "total_ms": 4500,
  "history": [
    {"attempt": 1, "exit_code": 1, "duration_ms": 2000},
    {"attempt": 2, "exit_code": 0, "duration_ms": 2500}
  ]
}
```

### XML
```xml
<result>
  <retry program="cargo" attempts="3" succeeded="true" successful_attempt="2" total_ms="4500">
    <attempt n="1" exit_code="1" duration_ms="2000"/>
    <attempt n="2" exit_code="0" duration_ms="2500"/>
  </retry>
</result>
```

## Examples

```bash
retry cargo test --attempts 3
retry cargo test --attempts 5 --delay 2s --backoff exp
retry cargo test --attempts 3 --timeout 2m --json
```

## Implementation Notes

- Phase 11.2 新增命令
- 实现在 `src/builtins/proc_compose.rs`
- 内部循环调用 `run` 逻辑
- backoff: linear = delay * N, exp = delay * 2^(N-1)
- 策略检查同 `run`
