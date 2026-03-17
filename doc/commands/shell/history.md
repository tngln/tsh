# `history` — 查看 session 命令历史

## Synopsis

```text
history [count:Int] [flags]
```

## Description

显示当前 session 的命令历史，默认从旧到新并附带序号。它的目标是帮助 AI Agent 快速复盘刚刚执行过什么、哪些命令失败了、哪些命令值得重试或继续跟进。

`history` 是交互辅助能力，不替代审计日志：

- `history` 面向快速复盘与重复执行决策
- 审计日志面向可追溯性与长期记录

默认只记录用户输入的顶层命令，不展开内部重试、隐式子操作或 `retry` 的内部 attempts。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `count` | Int | no | 仅显示最近 N 条历史 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--grep` | String | | 仅显示命令文本中包含该子串的历史项 |
| | `--clear` | Bool | false | 清空当前 session 历史 |

## Output

推荐字段：`id`, `command`, `timestamp`, `exit_code`, `duration_ms`。

### Text
```text
1   pwd                              exit=0   2ms
2   grep "TODO" src/                exit=0   8ms
3   run cargo check                  exit=101 1240ms
```

### Text (`history 2`)
```text
2   grep "TODO" src/                exit=0   8ms
3   run cargo check                  exit=101 1240ms
```

### Text (`history --grep cargo`)
```text
3   run cargo check                  exit=101 1240ms
4   run cargo test                   exit=0   5320ms
```

### JSON
```json
{
  "items": [
    {
      "id": 1,
      "command": "pwd",
      "timestamp": "2026-03-17T10:30:00Z",
      "exit_code": 0,
      "duration_ms": 2
    },
    {
      "id": 2,
      "command": "grep \"TODO\" src/",
      "timestamp": "2026-03-17T10:30:01Z",
      "exit_code": 0,
      "duration_ms": 8
    }
  ]
}
```

### XML
```xml
<result>
  <items>
    <item id="1" timestamp="2026-03-17T10:30:00Z" exit_code="0" duration_ms="2">
      <command>pwd</command>
    </item>
    <item id="2" timestamp="2026-03-17T10:30:01Z" exit_code="0" duration_ms="8">
      <command>grep "TODO" src/</command>
    </item>
  </items>
</result>
```

## Examples

```bash
history
history 20
history --grep cargo
history --json
history --clear
```

## Design Boundaries

- 不替代 Phase 6 的审计日志
- 不首发提供 `!<id>`、`history --rerun <id>` 等复杂重放语法，避免增加 shell 歧义
- 不记录内部子步骤，保证历史项与用户输入的一一对应关系清晰

## Implementation Notes

- Phase 5.7 新增命令
- 推荐实现在 `src/builtins/info.rs`
- 推荐存储模块：`src/history.rs`
- 记录时机：顶层命令完成后，写入 `id`, `command`, `timestamp`, `exit_code`, `duration_ms`
- `--clear` 仅清空当前 session 历史，不影响审计日志