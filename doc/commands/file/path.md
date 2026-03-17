# `path` — 路径工具箱

## Synopsis

```text
path <subcommand> [args...]
```

## Description

提供最小且确定性的路径处理能力，不引入脚本表达式系统。

支持子命令：`basename`, `dirname`, `ext`, `stem`, `normalize`, `join`。

## Subcommands

### `path basename`

```text
path basename <input:Path>
```

返回路径最后一个组件。

### `path dirname`

```text
path dirname <input:Path>
```

返回路径父目录。

### `path ext`

```text
path ext <input:Path>
```

返回扩展名（不带 `.`）。

### `path stem`

```text
path stem <input:Path>
```

返回文件名去扩展名后的部分。

### `path normalize`

```text
path normalize <input:Path>
```

归一化路径分隔符与 `.`/`..` 段（结果仍限制在工作区内）。

### `path join`

```text
path join <base:Path> <part:String...>
```

拼接路径片段并输出规范化结果。

## Output

### Text
```text
main.rs
```

### JSON
```json
{"value": "main.rs"}
```

### XML
```xml
<result value="main.rs"/>
```

## Examples

```bash
path basename src/main.rs
path dirname src/main.rs
path ext src/main.rs
path normalize .\\src\\..\\src\\main.rs
path join src builtins edit.rs
```

## Implementation Notes

- Phase 4 新增命令
- 推荐实现在 `src/builtins/fs.rs`
- 所有输出路径统一相对于工作区
