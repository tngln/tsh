# `patch` — 应用 unified diff 补丁

## Synopsis

```
patch <path:Path> [flags]
```

## Description

从 stdin 读取 unified diff 格式的补丁并应用到指定文件。适合大段替换场景。

- 默认从管道读取 diff 内容
- `--fuzz N` 允许模糊匹配上下文行（容忍 N 行偏差）
- `--dry-run` 预览变更而不实际修改

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path | yes | 要应用补丁的文件路径 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--stdin` | Bool | true | 从 stdin/管道读取 diff |
| | `--dry-run` | Bool | false | 预览变更 |
| | `--fuzz` | Int | 0 | 模糊匹配容忍行数 |

## Output

### Text
```
patched src/main.rs (2 hunks applied, 5 lines added, 3 lines removed)
```

### JSON
```json
{"path": "src/main.rs", "hunks_applied": 2, "lines_added": 5, "lines_removed": 3}
```

### XML
```xml
<result>
  <patch path="src/main.rs" hunks_applied="2" lines_added="5" lines_removed="3"/>
</result>
```

## Examples

```bash
echo "--- a/src/main.rs\n+++ b/src/main.rs\n@@ -1,3 +1,3 @@\n-old line\n+new line" | patch src/main.rs
patch src/main.rs --dry-run < changes.diff
```

## Implementation Notes

- Phase 2.2 新增命令
- 实现在 `src/builtins/edit.rs`
- 使用 `similar` crate 解析 unified diff
- 备份至 undo 栈
- 路径验证通过 `CapabilityPolicy`
