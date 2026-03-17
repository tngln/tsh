# `status` — 显示工作区变更状态

## Synopsis

```
status
```

## Description

显示工作区相对于最近一次 commit 的变更（added/modified/deleted 文件清单）。

如果尚未有任何 commit，则将所有文件视为 added。

## Arguments

无。

## Flags

无（仅全局 `--json`/`--xml`）。

## Output

### Text
```
modified: src/main.rs
added:    src/helper.rs
deleted:  src/old.rs
```

无变更时：
```
clean (no changes since commit #3)
```

### JSON
```json
{"added": ["src/helper.rs"], "modified": ["src/main.rs"], "deleted": ["src/old.rs"]}
```

### XML
```xml
<result>
  <status>
    <added>src/helper.rs</added>
    <modified>src/main.rs</modified>
    <deleted>src/old.rs</deleted>
  </status>
</result>
```

## Examples

```bash
status
status --json
```

## Implementation Notes

- Phase 7.1 新增命令
- 实现在 `src/builtins/vcs.rs`
- 遍历工作区文件，与最新 commit 的文件 hash 对比
- 忽略规则同 `commit`
