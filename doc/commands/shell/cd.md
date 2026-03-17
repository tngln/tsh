# `cd` — 切换工作目录

## Synopsis

```
cd [path:Path]
```

## Description

切换当前工作目录。路径必须在工作区边界内，否则报错。

- 无参数时切换到工作区根目录
- 支持 `..` 向上导航，但不可超出工作区根
- 支持相对路径和工作区相对路径

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path | no | 目标目录。省略时回到工作区根 |

## Flags

无（仅全局 `--json`/`--xml`）。

## Output

### Text
```
src/builtins
```
（输出切换后的当前目录，工作区相对路径）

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
cd src/builtins
# src/builtins

cd ..
# src

cd
# .
```

## Error Cases

```
error: path outside workspace boundary
  path: ../../other-project
  workspace: /home/user/project
```

## Implementation Notes

- 现有实现在 `src/builtins.rs`，迁移至 `src/builtins/nav.rs`
- 通过 `CapabilityPolicy` 验证目标路径在工作区内
- 更新 `CommandContext.cwd`
