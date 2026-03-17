# `ps-log` — 查看进程执行日志

## Synopsis

```
ps-log [flags]
```

## Description

从审计日志中提取外部进程相关的条目，展示历史执行记录。用于回溯和调试。

## Arguments

无。

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-n` | `--count` | Int | 50 | 最多显示的条目数 |
| | `--status` | Enum(ok,fail,timeout,killed) | | 按退出状态过滤 |

## Output

### Text
```
2026-03-17 10:30:05  cargo build       ok      1.2s
2026-03-17 10:30:12  cargo test        fail(1) 3.5s
2026-03-17 10:31:00  cargo check       ok      0.8s
2026-03-17 10:32:30  python script.py  timeout 30.0s
```

### JSON
```json
[
  {"timestamp": "2026-03-17T10:30:05Z", "program": "cargo", "args": ["build"], "exit_code": 0, "status": "ok", "duration_ms": 1200},
  {"timestamp": "2026-03-17T10:30:12Z", "program": "cargo", "args": ["test"], "exit_code": 1, "status": "fail", "duration_ms": 3500},
  {"timestamp": "2026-03-17T10:32:30Z", "program": "python", "args": ["script.py"], "exit_code": null, "status": "timeout", "duration_ms": 30000}
]
```

### XML
```xml
<result>
  <entries>
    <entry timestamp="2026-03-17T10:30:05Z" program="cargo" status="ok" exit_code="0" duration_ms="1200">
      <args>build</args>
    </entry>
    <entry timestamp="2026-03-17T10:30:12Z" program="cargo" status="fail" exit_code="1" duration_ms="3500">
      <args>test</args>
    </entry>
  </entries>
</result>
```

## Examples

```bash
ps-log
ps-log -n 10
ps-log --status fail
ps-log --status timeout --json
```

## Implementation Notes

- Phase 11.3 新增命令
- 实现在 `src/builtins/proc_info.rs`
- 从审计日志文件（`.tsh-audit.jsonl`）中过滤进程类型的条目
- 依赖 Phase 6.2 的审计日志基础设施
