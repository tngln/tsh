# `mv` — 移动或重命名文件

## Synopsis

```
mv <src:Path> <dst:Path> [flags]
```

## Description

移动文件或目录到新位置，或重命名。源和目标都必须在工作区内。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `src` | Path | yes | 源路径 |
| `dst` | Path | yes | 目标路径 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--dry-run` | Bool | false | 仅预览将要移动/重命名的结果，不实际修改 |

## Output

### Text
```
moved src/old.rs -> src/new.rs
```

### Text (--dry-run)
```
[dry-run] would move src/old.rs -> src/new.rs
```

### JSON
```json
{"src": "src/old.rs", "dst": "src/new.rs"}
```

### XML
```xml
<result>
  <move src="src/old.rs" dst="src/new.rs"/>
</result>
```

## Examples

```bash
mv src/old.rs src/new.rs
mv tests/ test_suite/
mv src/old.rs src/new.rs --dry-run
```

## Implementation Notes

- Phase 4 新增命令
- 实现在 `src/builtins/fs.rs`
- 路径验证通过 `CapabilityPolicy`（src 和 dst 都需 write）
