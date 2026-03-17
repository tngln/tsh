# `ast` — 结构化 / AST 搜索

## Synopsis

```text
ast <subcommand> [args...] [flags]
```

## Description

`ast` 提供独立于 `grep` 的结构化搜索能力，面向 AI Agent 做语言感知的 Best Effort Search。它不是完整语义分析器，也不是 LSP 替代品；其目标是在明确能力边界的前提下，稳定支持“找定义”“列成员”“看概要”“执行 raw query”等高频任务。

首发支持语言：

- Rust
- TypeScript / JavaScript
- Go

查询模式：

- **高级 DSL** — 适合日常使用
- **raw tree-sitter query** — 适合专家用户

## 子命令

### `ast find`

```text
ast find <target:String> [flags]
```

用于查找结构化匹配点。

`<target>` 支持：

- `def`
- `call`
- `refs`
- `import`

常用 flags：

| Long | Type | Default | Description |
|---|---|---|---|
| `--lang` | Enum(rust,ts,js,tsx,jsx,go,auto) | auto | 指定语言 |
| `--kind` | Enum(function,method,class,struct,enum,interface,variable,const,type,import,call) | | 限定符号种类 |
| `--name` | String | | 精确名称匹配 |
| `--name-regex` | Regex | | 名称正则 |
| `--path` | Glob | | 文件范围过滤 |
| `--limit` | Int | | 限制返回条数 |
| `--captures` | Bool | false | 输出 capture 信息 |

### `ast list`

```text
ast list <target:String> [flags]
```

用于列举某个结构内部的成员。

`<target>` 支持：

- `members`
- `methods`
- `params`
- `imports`

常用 flags：

| Long | Type | Default | Description |
|---|---|---|---|
| `--in` | String | | 在某个容器内列举，例如类名、结构体名 |
| `--of` | String | | 针对某个符号列举，例如函数参数 |
| `--lang` | Enum(rust,ts,js,tsx,jsx,go,auto) | auto | 指定语言 |
| `--path` | Glob | | 文件范围过滤 |
| `--limit` | Int | | 限制返回条数 |

### `ast outline`

```text
ast outline <path:Path> [flags]
```

输出文件 / 模块的低上下文结构概要。它与独立的 `outline` 命令语义一致，但挂在 `ast` 命令面下，便于后续统一结构化搜索入口。

常用 flags：

| Long | Type | Default | Description |
|---|---|---|---|
| `--lang` | Enum(rust,ts,js,tsx,jsx,go,auto) | auto | 指定语言 |
| `--kinds` | String | | 仅显示指定 kinds，逗号分隔 |
| `--include-nested` | Bool | false | 包含嵌套定义 |
| `--limit` | Int | | 限制返回条数 |

### `ast query`

```text
ast query <query:String> [flags]
```

直接执行 raw tree-sitter query。

常用 flags：

| Long | Type | Default | Description |
|---|---|---|---|
| `--lang` | Enum(rust,ts,js,tsx,jsx,go) | | 必填，指定 query 语言 |
| `--path` | Glob | | 文件范围过滤 |
| `--captures` | Bool | false | 输出 capture 信息 |
| `--limit` | Int | | 限制返回条数 |

### `ast langs`

```text
ast langs
```

输出当前支持语言及能力矩阵。

## Output

### Text (`ast find`)
```text
src/parser.rs:8:1   function  parse
src/parser.rs:42:1  method    parse_expr   parent=Parser
```

### Text (`ast list members`)
```text
Parser
  - new              method   src/parser.rs:8
  - parse            method   src/parser.rs:15
  - parse_expr       method   src/parser.rs:42
```

### Text (`ast outline`)
```text
src/parser.rs
  8   function  parse
  42  method    parse_expr   parent=Parser
  88  struct    Parser
```

### JSON
```json
{
  "schema_version": "1",
  "query_mode": "dsl",
  "matches": [
    {
      "path": "src/parser.rs",
      "language": "rust",
      "match_kind": "definition",
      "node_kind": "function",
      "name": "parse",
      "parent_name": null,
      "start_line": 8,
      "start_col": 1,
      "end_line": 20,
      "end_col": 2,
      "snippet": "fn parse(input: &str) -> Ast { ... }",
      "captures": {},
      "confidence": "exact"
    }
  ]
}
```

### XML
```xml
<result schema_version="1" query_mode="dsl">
  <matches>
    <match
      path="src/parser.rs"
      language="rust"
      match_kind="definition"
      node_kind="function"
      name="parse"
      start_line="8"
      start_col="1"
      end_line="20"
      end_col="2"
      confidence="exact">
      <snippet>fn parse(input: &amp;str) -&gt; Ast { ... }</snippet>
    </match>
  </matches>
</result>
```

## Capability Matrix

| Language | `find def` | `list members` | `list params` | `outline` | `find call` | `find refs` | `raw query` |
|---|---|---|---|---|---|---|---|
| Rust | exact | exact | exact | exact | best_effort | deferred | exact |
| TypeScript / JavaScript | exact | exact | exact | exact | best_effort | deferred | exact |
| Go | exact | exact | exact | exact | best_effort | deferred | exact |

其中：

- `exact` — 已明确实现，结构稳定
- `best_effort` — 基于语法结构，不承诺完整语义解析
- `deferred` — 首发不承诺实现

## Examples

```bash
ast find def --kind function --name parse --lang rust
ast find call --name println --lang rust --path "src/**/*.rs"
ast list members --in Parser --lang rust
ast list params --of parse --lang rust
ast outline src/parser.rs --lang rust
ast query --lang rust "(function_item name: (identifier) @name)"
ast langs --json
```

## Error Cases

```text
error: unsupported language for AST search
  language: python
  supported: rust, ts, js, go
```

```text
error: refs search is not fully supported for go
  mode: best_effort only
  hint: narrow by --name and --path, or use ast query directly
```

## Implementation Notes

- 规划详见 `doc/plan_semantic.md`
- 推荐实现入口：`src/builtins/ast.rs`
- 推荐核心模块：`src/ast/mod.rs`, `src/ast/lang.rs`, `src/ast/query.rs`, `src/ast/extract.rs`
- 底层使用 `tree-sitter` 及各语言 parser crate
- `ast outline` 与 `outline` 可以共享抽取层，但命令面可以同时保留
- 不允许静默降级为纯文本 grep 结果