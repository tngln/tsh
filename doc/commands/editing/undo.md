# `undo` — 撤销最后一次编辑

## Synopsis

```
undo <path:Path>
```

## Description

撤销对指定文件的最后一次编辑操作（write/replace/insert/delete/patch）。每个文件保留一级 undo。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path | yes | 要撤销编辑的文件路径 |

## Flags

无（仅全局 `--json`/`--xml`）。

## Output

### Text
```
undone src/main.rs (restored to 45 lines)
```

### JSON
```json
{"path": "src/main.rs", "action": "undo", "restored_lines": 45}
```

### XML
```xml
<result>
  <undo path="src/main.rs" restored_lines="45"/>
</result>
```

## Error Cases

```
error: nothing to undo for src/main.rs
```

## Examples

```bash
replace src/main.rs 10 15 "bad code"
undo src/main.rs
# 文件恢复到 replace 之前的状态
```

## Implementation Notes

- Phase 2.3 新增命令
- 实现在 `src/builtins/edit.rs`
- 每个文件在内存中保留一份旧版本（最近一次编辑前的状态）
- 不持久化：tsh 退出后 undo 历史丢失
