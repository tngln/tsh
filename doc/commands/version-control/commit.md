# `commit` — 提交工作区快照

## Synopsis

```
commit <message:String>
```

## Description

对工作区所有变更生成全量快照并提交。首次执行时自动初始化 `.tsh/` 存储目录。

设计特点：
- 无 staging area — 自动包含所有变更（add + commit 合一）
- 快照模型 — 每个 commit 存储变更文件的完整副本
- 线性历史 — 无分支、无合并

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `message` | String | yes | 提交消息 |

## Flags

无（仅全局 `--json`/`--xml`）。

## Output

### Text
```
[#3 f1e2d3c4] implement parser
  3 files changed: 2 added, 1 modified
```

### JSON
```json
{"id": 3, "hash": "f1e2d3c4", "message": "implement parser", "files_changed": 3, "added": 2, "modified": 1, "deleted": 0}
```

### XML
```xml
<result>
  <commit id="3" hash="f1e2d3c4">
    <message>implement parser</message>
    <files changed="3" added="2" modified="1" deleted="0"/>
  </commit>
</result>
```

## Examples

```bash
commit "baseline before refactor"
commit "implement parser" --json
```

## Implementation Notes

- Phase 7.1 新增命令
- 实现在 `src/builtins/vcs.rs`，核心逻辑在 `src/vcs.rs`
- 首次 commit 自动在工作区创建 `.tsh/commits/` 和 `.tsh/config`
- 遍历工作区文件，与上次 commit 比较（hash），记录 added/modified/deleted
- 变更文件完整拷贝到 `.tsh/commits/NNNN/`
- 忽略规则：`.tsh/`, `target/`, `.git/`, `.gitignore` 中的文件
- hash 使用 stdlib 实现简单 checksum
