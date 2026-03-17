# `find` — 查找文件

## Synopsis

```
find [path:Path] [flags]
```

## Description

在目录树中按名称、类型、扩展名或大小查找文件。默认遵守 `.gitignore`，输出工作区相对路径。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path | no | 搜索起点，默认当前目录 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-name` | `--name` | Glob | | 文件名 glob 匹配 |
| `-type` | `--type` | Enum(f,d) | | 过滤：`f` 文件，`d` 目录 |
| `-ext` | `--ext` | String | | 按扩展名过滤（不含 `.`） |
| `-L` | `--max-depth` | Int | 无限 | 最大搜索深度 |
| | `--size` | String | | 大小过滤：`+10K` (>10K), `-1M` (<1M) |

## Output

### Text
```
src/main.rs
src/shell.rs
src/parser.rs
src/builtins.rs
```

### JSON
```json
[
  {"path": "src/main.rs", "type": "file", "size": 245},
  {"path": "src/shell.rs", "type": "file", "size": 1200}
]
```

### XML
```xml
<result>
  <entries>
    <entry path="src/main.rs" type="file" size="245"/>
    <entry path="src/shell.rs" type="file" size="1200"/>
  </entries>
</result>
```

## Examples

```bash
find . --name "*.rs"
find src/ --type f --ext rs
find . --type d --max-depth 2
find . --size +10K
find . --name "test_*" --type f --json
```

## Implementation Notes

- Phase 3.2 新增命令
- 实现在 `src/builtins/search.rs`
- 使用 `ignore` crate 遍历（自动遵守 .gitignore）
- 使用 `globset` crate 做 glob 匹配
- 路径验证通过 `CapabilityPolicy`
