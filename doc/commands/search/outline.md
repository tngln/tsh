# `outline` — 输出文件结构概要

## Synopsis

```text
outline <path:Path> [flags]
```

## Description

按文件输出 top-level 符号概要，作为 `read` 之前的低上下文入口。它的目标不是替代 AST 搜索，而是在读取整文件前先回答一个更省 token 的问题：这个文件里有什么定义。

默认行为：

- 只显示 top-level symbol
- 路径必须在工作区内
- `--lang auto` 时按扩展名推断语言
- 输出稳定且尽量短，适合 AI Agent 快速决策后续动作

与其他命令的关系：

- 比 `read` 更省上下文
- 比 `grep` 更偏结构，不做文本匹配
- 比 `ast find` 更偏概览，不做精确查询

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path | yes | 要生成结构概要的文件路径 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--lang` | Enum(auto,rust,ts,js,go) | auto | 指定语言；默认按扩展名推断 |
| | `--include-nested` | Bool | false | 包含嵌套定义 |
| | `--kinds` | String | | 仅显示指定 kinds，逗号分隔 |
| | `--limit` | Int | | 限制返回条数 |

`--kinds` 支持的推荐值：`function,method,class,struct,enum,interface,const,type,import`。

## Output

### Text
```text
src/parser.rs
  8   function  parse
  42  method    parse_expr      parent=Parser
  88  struct    Parser
```

### JSON
```json
{
  "path": "src/parser.rs",
  "language": "rust",
  "symbols": [
    {"line": 8, "kind": "function", "name": "parse"},
    {"line": 42, "kind": "method", "name": "parse_expr", "parent": "Parser"},
    {"line": 88, "kind": "struct", "name": "Parser"}
  ]
}
```

### XML
```xml
<result>
  <file path="src/parser.rs" language="rust">
    <symbol line="8" kind="function" name="parse"/>
    <symbol line="42" kind="method" name="parse_expr" parent="Parser"/>
    <symbol line="88" kind="struct" name="Parser"/>
  </file>
</result>
```

## Examples

```bash
outline src/parser.rs
outline src/parser.rs --lang rust
outline src/parser.rs --kinds function,struct
outline src/main.ts --include-nested --json
```

## Error Cases

```text
error: unsupported language for outline
  file: src/script.py
  detected: python
  supported: rust, ts, js, go
```

## Implementation Notes

- Phase 3.3 新增命令
- 实现在 `src/builtins/search.rs`
- 首发可复用 AST/符号提取层，但命令语义保持“概要优先”
- 若语言不支持 AST，则直接报 `unsupported language`，不静默降级为文本扫描
- 与 `ast outline` 的语义保持一致；若后续统一命令面，可保留 `outline` 作为快捷入口