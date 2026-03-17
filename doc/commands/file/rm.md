# `rm` — 删除文件或目录

## Synopsis

```
rm <path:Path> [flags]
```

## Description

删除文件或目录。删除目录需要 `-r` flag。始终打印被删除的内容（安全考量，AI Agent 可以确认删除了什么）。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path | yes | 要删除的路径 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-r` | `--recursive` | Bool | false | 递归删除目录 |
| `-f` | `--force` | Bool | false | 忽略不存在的文件（不报错） |
| | `--dry-run` | Bool | false | 仅预览将要删除的内容，不实际删除 |

## Output

### Text
```
removed src/old.rs
```
或（目录递归删除）：
```
removed src/old/ (3 files, 1 directory)
```

### Text (--dry-run)
```
[dry-run] would remove src/old/ (3 files, 1 directory)
```

### JSON
```json
{"path": "src/old", "files_removed": 3, "dirs_removed": 1}
```

### XML
```xml
<result>
  <removed path="src/old" files_removed="3" dirs_removed="1"/>
</result>
```

## Examples

```bash
rm src/old.rs
rm -r src/deprecated/
rm -f maybe_exists.txt
rm -r src/deprecated/ --dry-run
```

## Implementation Notes

- Phase 4 新增命令
- 实现在 `src/builtins/fs.rs`
- 路径验证通过 `CapabilityPolicy`（必须在 writable 路径内，deny 路径禁止删除）
- 始终输出删除内容，便于审计
