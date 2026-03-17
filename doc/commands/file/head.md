# `head` — 显示文件开头

## Synopsis

```
head <path:Path> [flags]
```

## Description

显示文件的前 N 行，带行号。默认 20 行。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path | yes | 文件路径 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-n` | `--lines` | Int | 20 | 显示的行数 |

## Output

### Text
```
  1 │ # README
  2 │
  3 │ This is my project.
```

### JSON
```json
{
  "path": "README.md",
  "lines": [
    {"number": 1, "content": "# README"},
    {"number": 2, "content": ""},
    {"number": 3, "content": "This is my project."}
  ],
  "total_lines": 50,
  "shown": 3
}
```

### XML
```xml
<result>
  <file path="README.md" total_lines="50" shown="3">
    <line number="1"># README</line>
    <line number="2"></line>
    <line number="3">This is my project.</line>
  </file>
</result>
```

## Examples

```bash
head src/main.rs
head -n 5 Cargo.toml
head --lines 100 src/lib.rs --json
```

## Implementation Notes

- Phase 4 新增命令
- 实现在 `src/builtins/fs.rs`
- 等价于 `read <path> 1 N`，但语义更明确
