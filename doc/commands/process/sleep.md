# `sleep` — 等待指定时长

## Synopsis

```text
sleep <duration:Duration>
```

## Description

阻塞当前命令流指定时长。常用于后台任务轮询与节流。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `duration` | Duration | yes | 等待时长（如 `200ms`, `2s`, `1m`） |

## Flags

无（仅全局 `--json`/`--xml`）。

## Output

### Text
```text
slept 2s
```

### JSON
```json
{"slept_ms": 2000}
```

### XML
```xml
<result slept_ms="2000"/>
```

## Examples

```bash
sleep 500ms
spawn cargo test --tag test
sleep 2s
jobs
```

## Implementation Notes

- Phase 11 新增命令
- 推荐实现在 `src/builtins/process.rs`
- 仅影响当前执行流，不管理后台任务状态
