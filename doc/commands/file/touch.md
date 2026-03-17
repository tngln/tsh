# `touch` — 创建空文件

## Synopsis

```
touch <path:Path>
```

## Description

创建空文件。如果文件已存在，更新其修改时间。自动创建不存在的父目录。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path | yes | 文件路径 |

## Flags

无（仅全局 `--json`/`--xml`）。

## Output

### Text
```
touched src/new_module.rs
```

### JSON
```json
{"path": "src/new_module.rs", "created": true}
```

### XML
```xml
<result>
  <file path="src/new_module.rs" created="true"/>
</result>
```

## Examples

```bash
touch src/new_module.rs
touch tests/test_parser.rs
```

## Implementation Notes

- Phase 4 新增命令
- 实现在 `src/builtins/fs.rs`
- 自动创建父目录
- 路径验证通过 `CapabilityPolicy`
