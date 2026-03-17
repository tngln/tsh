# `log` — 显示提交历史

## Synopsis

```
log [flags]
```

## Description

显示提交历史，从新到旧排列。默认最多显示 20 条。

## Arguments

无。

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-n` | `--count` | Int | 20 | 最多显示的提交数 |
| | `--oneline` | Bool | false | 每个 commit 一行 |

## Output

### Text
```
#3  f1e2d3c4  implement parser              2026-03-17 10:35:00
#2  a1b2c3d4  add shell module               2026-03-17 10:30:00
#1  e5f6a7b8  initial commit                 2026-03-17 10:25:00
```

### Text (--oneline)
```
#3 f1e2d3c4 implement parser
#2 a1b2c3d4 add shell module
#1 e5f6a7b8 initial commit
```

### JSON
```json
[
  {"id": 3, "hash": "f1e2d3c4", "message": "implement parser", "timestamp": "2026-03-17T10:35:00Z"},
  {"id": 2, "hash": "a1b2c3d4", "message": "add shell module", "timestamp": "2026-03-17T10:30:00Z"}
]
```

### XML
```xml
<result>
  <commits>
    <commit id="3" hash="f1e2d3c4" timestamp="2026-03-17T10:35:00Z">
      <message>implement parser</message>
    </commit>
    <commit id="2" hash="a1b2c3d4" timestamp="2026-03-17T10:30:00Z">
      <message>add shell module</message>
    </commit>
  </commits>
</result>
```

## Examples

```bash
log
log -n 5
log --oneline
log --json
```

## Implementation Notes

- Phase 7.1 新增命令
- 实现在 `src/builtins/vcs.rs`
- 读取 `.tsh/commits/NNNN.json` 文件的元数据
