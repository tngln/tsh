# `diff` — 比较两个文件

## Synopsis

```
diff <file1:Path> <file2:Path> [flags]
```

## Description

以 unified diff 格式显示两个文件之间的差异。

注意：与 VCS 的 `diff-commit` 不同，`diff` 比较的是两个具体文件，而非 commit 之间的变更。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `file1` | Path | yes | 第一个文件（旧） |
| `file2` | Path | yes | 第二个文件（新） |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-u` | `--unified` | Int | 3 | unified diff 上下文行数 |
| | `--stat` | Bool | false | 只显示文件级统计（增/删行数） |
| | `--line-numbers` | Bool | true | 输出中显示行号 |

## Output

### Text
```
--- a/src/main.rs
+++ b/src/main_v2.rs
@@ -1,5 +1,6 @@
 fn main() {
-    println!("old");
+    println!("new");
+    init();
 }
```

### Text (--stat)
```
src/main.rs -> src/main_v2.rs: 1 insertion, 1 deletion
```

### JSON
```json
{
  "file1": "src/main.rs",
  "file2": "src/main_v2.rs",
  "hunks": [
    {
      "old_start": 1,
      "old_lines": 5,
      "new_start": 1,
      "new_lines": 6,
      "changes": [
        {"type": "context", "line": 1, "content": "fn main() {"},
        {"type": "delete", "line": 2, "content": "    println!(\"old\");"},
        {"type": "insert", "line": 2, "content": "    println!(\"new\");"},
        {"type": "insert", "line": 3, "content": "    init();"},
        {"type": "context", "line": 3, "content": "}"}
      ]
    }
  ]
}
```

### XML
```xml
<result>
  <diff file1="src/main.rs" file2="src/main_v2.rs">
    <hunk old_start="1" old_lines="5" new_start="1" new_lines="6">
      <context line="1">fn main() {</context>
      <delete line="2">    println!("old");</delete>
      <insert line="2">    println!("new");</insert>
      <insert line="3">    init();</insert>
      <context line="3">}</context>
    </hunk>
  </diff>
</result>
```

## Examples

```bash
diff src/main.rs src/main_v2.rs
diff --stat old.rs new.rs
diff -u 5 src/a.rs src/b.rs --json
```

## Implementation Notes

- Phase 3.4 新增命令
- 实现在 `src/builtins/text.rs`
- 使用 `similar` crate 计算 diff
- 路径验证通过 `CapabilityPolicy`
