# `pwd` — 打印当前工作目录

## Synopsis

```
pwd
```

## Description

输出当前工作目录的工作区相对路径。无参数、无 flag。是最简单的内建命令之一。

如果当前目录就是工作区根目录，输出 `.`。

## Arguments

无。

## Flags

无（仅全局 `--json`/`--xml`）。

## Output

### Text
```
src/builtins
```

### JSON
```json
{"path": "src/builtins"}
```

### XML
```xml
<result>
  <path>src/builtins</path>
</result>
```

## Examples

```bash
pwd
# src/builtins

pwd --json
# {"path": "src/builtins"}
```

## Implementation Notes

- 现有实现在 `src/builtins.rs` 中，迁移至 `src/builtins/nav.rs`
- 从 `CommandContext.cwd` 中获取，计算相对于 workspace root 的路径
- Phase 1 迁移到 `Command` trait 实现
