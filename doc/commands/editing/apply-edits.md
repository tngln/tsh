# `apply-edits` — 批量应用编辑操作

## Synopsis

```
apply-edits <json_path:Path> [flags]
```

## Description

从 JSON 文件读取批量编辑操作并原子性地应用。所有操作要么全部成功，要么全部回滚。

这是 AI Agent 执行复杂多文件重构的首选方式 — 将所有编辑打包到一个 JSON 文件中，一次性提交。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `json_path` | Path | yes | 包含编辑操作的 JSON 文件路径 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--dry-run` | Bool | false | 预览变更，不实际修改任何文件 |

## Input 格式

```json
{
  "edits": [
    {"path": "src/main.rs", "action": "replace", "start": 10, "end": 15, "content": "new code\n"},
    {"path": "src/lib.rs", "action": "insert", "line": 1, "content": "// header\n"},
    {"path": "src/old.rs", "action": "delete_file"}
  ]
}
```

支持的 action:
- `replace`: 替换行范围（需要 start, end, content）
- `insert`: 插入行（需要 line, content）
- `delete`: 删除行范围（需要 start, end）
- `write`: 写入整个文件（需要 content）
- `delete_file`: 删除文件

## Output

### Text
```
applied 3 edits:
  replace src/main.rs lines 10-15
  insert src/lib.rs at line 1
  delete_file src/old.rs
```

### JSON
```json
{
  "edits_applied": 3,
  "results": [
    {"path": "src/main.rs", "action": "replace", "ok": true},
    {"path": "src/lib.rs", "action": "insert", "ok": true},
    {"path": "src/old.rs", "action": "delete_file", "ok": true}
  ]
}
```

### XML
```xml
<result>
  <edits applied="3">
    <edit path="src/main.rs" action="replace" ok="true"/>
    <edit path="src/lib.rs" action="insert" ok="true"/>
    <edit path="src/old.rs" action="delete_file" ok="true"/>
  </edits>
</result>
```

## Error & Rollback

任何一个编辑操作失败时，所有已完成的操作自动回滚：

```
error: edit failed, all changes rolled back
  failed at: edit #2 (insert src/lib.rs)
  reason: line 999 out of bounds (file has 50 lines)
  rolled back: 1 edit
```

## Examples

```bash
apply-edits refactor.json
apply-edits refactor.json --dry-run
```

## Implementation Notes

- Phase 2.2 新增命令
- 实现在 `src/builtins/edit.rs`
- 事务性执行：先备份所有涉及的文件，执行所有编辑，任何失败时全部恢复
- 路径验证：所有涉及的路径通过 `CapabilityPolicy` 检查
