# `revert` — 恢复到指定 commit

## Synopsis

```
revert <ref:Ref> [flags]
```

## Description

将工作区恢复到指定 commit 的状态。这是一个破坏性操作 — 当前未提交的变更将被覆盖。

ref 语法同 `show`：`@`, `@~N`, `#N`, hash 前缀。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `ref` | Ref | yes | 目标 commit 引用 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--dry-run` | Bool | false | 预览将要恢复的文件列表 |

## Output

### Text
```
reverted to commit #2 (a1b2c3d4)
  restored:  src/main.rs, Cargo.toml
  removed:   src/parser.rs
  3 files affected
```

### Text (--dry-run)
```
[dry-run] would revert to commit #2 (a1b2c3d4)
  would restore: src/main.rs, Cargo.toml
  would remove:  src/parser.rs
```

### JSON
```json
{"reverted_to": {"id": 2, "hash": "a1b2c3d4"}, "restored": ["src/main.rs", "Cargo.toml"], "removed": ["src/parser.rs"]}
```

### XML
```xml
<result>
  <revert to_id="2" to_hash="a1b2c3d4">
    <restored>src/main.rs</restored>
    <restored>Cargo.toml</restored>
    <removed>src/parser.rs</removed>
  </revert>
</result>
```

## Examples

```bash
revert @~1
revert #1
revert @~2 --dry-run
revert abc123
```

## Implementation Notes

- Phase 7.1 新增命令
- 实现在 `src/builtins/vcs.rs`
- 从 `.tsh/commits/NNNN/` 恢复文件快照到工作区
- 需要累积恢复：从 commit 1 到目标 commit，逐步应用所有快照
