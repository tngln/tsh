# `tail` — 显示文件末尾

## Synopsis

```
tail <path:Path> [flags]
```

## Description

显示文件的最后 N 行，带行号。默认 20 行。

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
 48 │     shell.run();
 49 │ }
 50 │
```

### JSON
```json
{
  "path": "src/main.rs",
  "lines": [
    {"number": 48, "content": "    shell.run();"},
    {"number": 49, "content": "}"},
    {"number": 50, "content": ""}
  ],
  "total_lines": 50,
  "shown": 3
}
```

### XML
```xml
<result>
  <file path="src/main.rs" total_lines="50" shown="3">
    <line number="48">    shell.run();</line>
    <line number="49">}</line>
    <line number="50"></line>
  </file>
</result>
```

## Examples

```bash
tail src/main.rs
tail -n 10 Cargo.toml
tail --lines 5 log.txt --json
```

## Implementation Notes

- Phase 4 新增命令
- 实现在 `src/builtins/fs.rs`
