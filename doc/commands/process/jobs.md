# `jobs` — 列出后台进程

## Synopsis

```
jobs [flags]
```

## Description

列出所有通过 `spawn` 启动的后台进程，显示其状态、运行时间和标签。

## Arguments

无。

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--all` | Bool | false | 包含已完成的 job（默认只显示 running） |

## Output

### Text
```
#1  running   12345  cargo build       [build]     3.2s
#2  running   12346  cargo test        [test]      1.5s
```

### Text (--all)
```
#1  done(0)   -      cargo build       [build]     5.0s
#2  running   12346  cargo test        [test]      1.5s
#3  failed(1) -      cargo clippy      [lint]      2.1s
```

### JSON
```json
[
  {"job_id": 1, "status": "running", "pid": 12345, "program": "cargo", "args": ["build"], "tag": "build", "elapsed_ms": 3200},
  {"job_id": 2, "status": "running", "pid": 12346, "program": "cargo", "args": ["test"], "tag": "test", "elapsed_ms": 1500}
]
```

### XML
```xml
<result>
  <jobs>
    <job id="1" status="running" pid="12345" program="cargo" tag="build" elapsed_ms="3200"/>
    <job id="2" status="running" pid="12346" program="cargo" tag="test" elapsed_ms="1500"/>
  </jobs>
</result>
```

## Examples

```bash
jobs
jobs --all
jobs --json
```

## Implementation Notes

- Phase 11.1 新增命令
- 实现在 `src/builtins/process.rs`
- 从 `JobManager` 读取所有 job 状态
