# `show` — 显示 commit 详情

## Synopsis

```
show <ref:Ref> [flags]
```

## Description

显示指定 commit 的详细信息：元数据和文件变更的 diff。

ref 语法：
- `@` — 最新 commit
- `@~1`, `@~N` — 往前 N 个 commit
- `abc123` — hash 前缀匹配
- `#3` — 第 3 次 commit

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `ref` | Ref | yes | commit 引用（序号、hash 前缀、`@` 语法） |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--stat` | Bool | false | 只显示文件级统计 |

## Output

### Text
```
commit #3 f1e2d3c4
Date:    2026-03-17 10:35:00 UTC
Message: implement parser

  added:    src/parser.rs
  modified: src/main.rs, Cargo.toml

--- a/src/main.rs
+++ b/src/main.rs
@@ -1,3 +1,5 @@
 fn main() {
+    let parser = Parser::new();
+    parser.parse();
 }
```

### Text (--stat)
```
commit #3 f1e2d3c4
  implement parser
  2 files added, 1 modified, 0 deleted
```

### JSON
```json
{
  "id": 3,
  "hash": "f1e2d3c4",
  "message": "implement parser",
  "timestamp": "2026-03-17T10:35:00Z",
  "files": {"added": ["src/parser.rs"], "modified": ["src/main.rs", "Cargo.toml"], "deleted": []},
  "diff": [...]
}
```

### XML
```xml
<result>
  <commit id="3" hash="f1e2d3c4" timestamp="2026-03-17T10:35:00Z">
    <message>implement parser</message>
    <files>
      <added>src/parser.rs</added>
      <modified>src/main.rs</modified>
      <modified>Cargo.toml</modified>
    </files>
  </commit>
</result>
```

## Examples

```bash
show @
show @~1
show #2
show abc123 --stat
show @ --json
```

## Implementation Notes

- Phase 7.1 新增命令
- 实现在 `src/builtins/vcs.rs`
- ref 解析逻辑在 `src/vcs.rs`
- diff 生成使用 `similar` crate（与 `diff` 命令共享）
