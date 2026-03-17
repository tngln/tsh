# `timeout` — 带超时执行命令

## Synopsis

```
timeout <duration:Duration> <program:String> [args:String...]
```

## Description

带超时执行外部命令。语法糖，等价于 `run --timeout <duration> <program> [args...]`。

提供与 coreutils `timeout` 相似的简洁语法。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `duration` | Duration | yes | 超时时间（如 `30s`, `5m`, `1h`） |
| `program` | String | yes | 程序名 |
| `args` | String... | no | 程序参数 |

## Flags

无（仅全局 `--json`/`--xml`）。

## Output

与 `run` 完全相同。

### Text
```
cargo test finished (exit 0, 12.3s)
...
```

### JSON
```json
{"exit_code": 0, "stdout": "...", "stderr": "...", "duration_ms": 12300, "timed_out": false}
```

## Examples

```bash
timeout 30s cargo build
timeout 5m cargo test
timeout 10s python script.py --json
```

## Implementation Notes

- Phase 11.2 新增命令
- 实现在 `src/builtins/process.rs`
- 内部直接委托给 `run --timeout`
- 策略检查同 `run`
