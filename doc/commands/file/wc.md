# `wc` — 统计行数/词数/字节数

## Synopsis

```
wc <path:Path...> [flags]
```

## Description

统计一个或多个文件的行数、词数和字节数。默认输出全部三项。可通过 flag 选择只输出其中一项。

多个文件时额外输出 total 行。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path... | yes | 一个或多个文件路径 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-l` | `--lines` | Bool | false | 只输出行数 |
| `-w` | `--words` | Bool | false | 只输出词数 |
| `-c` | `--bytes` | Bool | false | 只输出字节数 |

## Output

### Text
```
  45   120  1234  src/main.rs
  30    80   890  src/lib.rs
  75   200  2124  total
```

### Text (-l)
```
45  src/main.rs
```

### JSON
```json
[
  {"path": "src/main.rs", "lines": 45, "words": 120, "bytes": 1234},
  {"path": "src/lib.rs", "lines": 30, "words": 80, "bytes": 890}
]
```

### XML
```xml
<result>
  <files>
    <file path="src/main.rs" lines="45" words="120" bytes="1234"/>
    <file path="src/lib.rs" lines="30" words="80" bytes="890"/>
  </files>
</result>
```

## Examples

```bash
wc src/main.rs
wc -l src/*.rs
wc --bytes Cargo.toml
```

## Implementation Notes

- Phase 4 新增命令
- 实现在 `src/builtins/fs.rs`
- 支持从管道接收文件内容（`cat file | wc -l`）
