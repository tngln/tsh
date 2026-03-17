# `ls` — 列出目录内容

## Synopsis

```
ls [path:Path] [flags]
```

## Description

列出指定目录（默认当前目录）的内容。输出包含文件名、类型和大小。

- 默认不递归，只显示一层
- 默认不显示隐藏文件（以 `.` 开头）
- 文本模式渲染为对齐表格，JSON 模式输出 `Table` 类型

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path | no | 目标目录，默认当前目录 `.` |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-a` | `--all` | Bool | false | 显示隐藏文件 |
| `-l` | `--long` | Bool | false | 详细格式（含权限、大小、修改时间） |
| `-r` | `--recursive` | Bool | false | 递归列出子目录 |
| `-S` | `--sort-size` | Bool | false | 按大小排序 |

## Output

### Text
```
name          type   size
src/          dir    -
Cargo.toml    file   245B
README.md     file   1.2K
```

### Text (--long)
```
name          type   size     modified
src/          dir    -        2026-03-17 10:30
Cargo.toml    file   245B     2026-03-17 10:25
README.md     file   1.2K     2026-03-16 14:00
```

### JSON
```json
[
  {"name": "src", "type": "dir", "size": null},
  {"name": "Cargo.toml", "type": "file", "size": 245},
  {"name": "README.md", "type": "file", "size": 1234}
]
```

### XML
```xml
<result>
  <entries>
    <entry name="src" type="dir"/>
    <entry name="Cargo.toml" type="file" size="245"/>
    <entry name="README.md" type="file" size="1234"/>
  </entries>
</result>
```

## Examples

```bash
ls
ls src/
ls -al
ls --long --json
```

## Implementation Notes

- 现有实现在 `src/builtins.rs`，迁移至 `src/builtins/fs.rs`
- Phase 1 迁移时将输出改为 `Output::Table`
- 路径验证通过 `CapabilityPolicy`
