# `cp` — 复制文件或目录

## Synopsis

```
cp <src:Path> <dst:Path> [flags]
```

## Description

复制文件或目录。复制目录需要 `-r` flag。目标路径的父目录自动创建。

- 目标已存在时覆盖（文件）或合并（目录）
- 源和目标都必须在工作区内

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `src` | Path | yes | 源路径 |
| `dst` | Path | yes | 目标路径 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-r` | `--recursive` | Bool | false | 递归复制目录 |
| | `--dry-run` | Bool | false | 仅预览将要复制的文件，不实际写入 |

## Output

### Text
```
copied src/main.rs -> src/main.rs.bak
```

### Text (--dry-run)
```
[dry-run] would copy src/main.rs -> src/main.rs.bak (1 file)
```

### JSON
```json
{"src": "src/main.rs", "dst": "src/main.rs.bak", "files_copied": 1}
```

### XML
```xml
<result>
  <copy src="src/main.rs" dst="src/main.rs.bak" files_copied="1"/>
</result>
```

## Examples

```bash
cp src/main.rs src/main.rs.bak
cp -r src/ src_backup/
cp -r src/ src_backup/ --dry-run
```

## Implementation Notes

- Phase 4 新增命令
- 实现在 `src/builtins/fs.rs`
- 路径验证通过 `CapabilityPolicy`（src 需 read，dst 需 write）
