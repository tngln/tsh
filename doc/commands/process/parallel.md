# `parallel` — 并行执行多个命令

## Synopsis

```
parallel <cmd:String...> [flags]
```

## Description

并行执行多个外部命令，收集所有结果。每个命令以 `--` 分隔，或使用 `--cmd` 多次指定。

适合同时运行编译检查、lint、测试等独立任务。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `cmd` | String... | yes | 要执行的命令列表，以 `--` 分隔 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-j` | `--max-jobs` | Int | 8 | 最大并行数 |
| | `--fail-fast` | Bool | false | 任一命令失败时立即终止其余 |
| | `--timeout` | Duration | 5m | 整体超时时间 |

## Output

### Text
```
[1/3] cargo check     ✓  (0.8s)
[2/3] cargo clippy    ✗  (1.2s, exit 1)
[3/3] cargo test      ✓  (3.5s)

2 succeeded, 1 failed (3.5s total)
```

### JSON
```json
{
  "results": [
    {"index": 0, "cmd": "cargo check", "exit_code": 0, "stdout": "...", "duration_ms": 800},
    {"index": 1, "cmd": "cargo clippy", "exit_code": 1, "stdout": "...", "duration_ms": 1200},
    {"index": 2, "cmd": "cargo test", "exit_code": 0, "stdout": "...", "duration_ms": 3500}
  ],
  "total_ms": 3500,
  "succeeded": 2,
  "failed": 1
}
```

### XML
```xml
<result>
  <parallel total_ms="3500" succeeded="2" failed="1">
    <cmd index="0" exit_code="0" duration_ms="800">cargo check</cmd>
    <cmd index="1" exit_code="1" duration_ms="1200">cargo clippy</cmd>
    <cmd index="2" exit_code="0" duration_ms="3500">cargo test</cmd>
  </parallel>
</result>
```

## Examples

```bash
parallel cargo check -- cargo clippy -- cargo test
parallel -j 4 cargo check -- cargo test
parallel --fail-fast cargo build -- cargo test --json
```

## Implementation Notes

- Phase 11.2 新增命令
- 实现在 `src/builtins/proc_compose.rs`
- 使用 `std::thread` 并行启动子进程
- 受 `max_concurrent` (8) 全局上限约束
- 每个 cmd 独立策略检查
