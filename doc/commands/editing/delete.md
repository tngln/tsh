# `delete` — 删除文件中的行

## Synopsis

```
delete <path:Path> <start:Int> <end:Int>
```

## Description

删除文件中 start 到 end 行（1-indexed, inclusive）。删除前自动备份旧内容到 undo 栈。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path | yes | 目标文件路径 |
| `start` | Int | yes | 起始行号（1-indexed, inclusive） |
| `end` | Int | yes | 结束行号（1-indexed, inclusive） |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--dry-run` | Bool | false | 预览变更，不实际修改文件 |

## Output

### Text
```
deleted src/main.rs lines 10-15 (6 lines removed, 39 total)
```

### JSON
```json
{"path": "src/main.rs", "action": "delete", "lines_removed": 6, "total_lines": 39}
```

### XML
```xml
<result>
  <edit path="src/main.rs" action="delete" lines_removed="6" total_lines="39"/>
</result>
```

## Examples

```bash
delete src/main.rs 10 15
delete src/lib.rs 1 3 --dry-run
```

## Implementation Notes

- Phase 2.1 新增命令
- 实现在 `src/builtins/edit.rs`
- 备份至 undo 栈
- 路径验证通过 `CapabilityPolicy`
