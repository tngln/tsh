# `pipe` — 外部命令管道

## Synopsis

```
pipe <cmd1:String> -- <cmd2:String> [-- <cmd3:String>...] [flags]
```

## Description

将多个外部命令串成管道（stdout→stdin），每个命令独立受策略检查。

与 Phase 5 的 `|` 管道不同：Phase 5 的管道仅限 builtin 间；`pipe` 命令显式用于外部进程间管道。

使用 `--` 分隔各命令及其参数。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `cmd1` | String | yes | 第一个命令（含参数，`--` 前的部分） |
| `cmd2` | String | yes | 第二个命令（含参数） |
| `cmd3+` | String... | no | 更多管道阶段 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--timeout` | Duration | 30s | 整个管道的超时时间 |

## Output

### Text
```
(最后一个命令的 stdout)
```

### JSON
```json
{
  "exit_code": 0,
  "stdout": "...",
  "stderr": "...",
  "stages": [
    {"program": "cargo", "args": ["check", "--message-format=json"], "exit_code": 0},
    {"program": "grep", "args": ["error"], "exit_code": 0}
  ],
  "duration_ms": 2500
}
```

### XML
```xml
<result>
  <pipe exit_code="0" duration_ms="2500">
    <stage program="cargo" exit_code="0"/>
    <stage program="grep" exit_code="0"/>
    <stdout>...</stdout>
  </pipe>
</result>
```

## Examples

```bash
pipe cargo check --message-format=json -- grep error
pipe cat data.csv -- sort -- uniq
```

## 安全约束

- 管道深度不超过 `max_pipeline_depth` (默认 16)
- 每个阶段的 program 独立检查策略
- 整个管道受统一超时控制

## Implementation Notes

- Phase 11.2 新增命令
- 实现在 `src/builtins/proc_compose.rs`
- 使用 `std::process::Stdio::piped()` 串联子进程
- 超时监控覆盖整个管道链
