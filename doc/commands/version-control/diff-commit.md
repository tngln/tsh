# `diff-commit` — 比较 commit 间差异

## Synopsis

```
diff-commit [ref1:Ref] [ref2:Ref]
```

## Description

比较两个 commit 之间的文件差异，或工作区与 commit 之间的差异。

行为根据参数数量变化：
- 无参数：工作区 vs 最新 commit
- 1 个参数：工作区 vs 指定 commit
- 2 个参数：ref1 vs ref2

ref 语法同 `show`：`@`, `@~N`, `#N`, hash 前缀。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `ref1` | Ref | no | 第一个 commit 引用 |
| `ref2` | Ref | no | 第二个 commit 引用 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--stat` | Bool | false | 只显示文件级统计 |

## Output

### Text
```
--- a/src/main.rs
+++ b/src/main.rs
@@ -5,3 +5,5 @@
 fn main() {
+    let parser = Parser::new();
+    parser.parse();
     shell.run();
 }
```

### JSON
```json
{
  "ref1": "#1",
  "ref2": "#2",
  "files": [
    {
      "path": "src/main.rs",
      "status": "modified",
      "hunks": [...]
    }
  ]
}
```

### XML
```xml
<result>
  <diff ref1="#1" ref2="#2">
    <file path="src/main.rs" status="modified">
      <hunk old_start="5" new_start="5">...</hunk>
    </file>
  </diff>
</result>
```

## Examples

```bash
diff-commit
diff-commit @~1
diff-commit #1 #2
diff-commit @~2 @ --stat
diff-commit --json
```

## Implementation Notes

- Phase 7.1 新增命令
- 实现在 `src/builtins/vcs.rs`
- diff 生成复用 `similar` crate
- 无参数时等价于 `diff-commit @`（工作区 vs HEAD）
