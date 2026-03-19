# `ast patch` — 结构化 / AST 驱动编辑

## Synopsis

```text
ast patch <action:String> [flags]
```

## Description

`ast patch` 提供基于 AST 的结构化编辑入口。它的目标不是替代 `replace`、`insert`、`patch` 这些文本编辑原语，而是把 AI 常见的多步工作流：

1. 先 `outline` / `ast find`
2. 再 `read` 相关结构
3. 再计算插入点或替换范围
4. 最后调用文本编辑命令

压缩成一个低歧义、结构校验优先的操作。

核心原则：

- **AST 负责定位与校验**
- **文本编辑层负责落盘**
- **歧义时失败，不猜测**

也就是说，`ast patch` 应生成一个结构化的 edit plan，然后复用现有 `insert` / `replace` / `apply-edits` / `undo` 基础设施执行。

## Supported Actions

建议首批 action：

- `add-import`
- `replace-body`
- `add-method`
- `add-member`
- `rename-symbol`

其中：

- `add-import` 最稳定，适合作为首发第一批
- `replace-body` 次之，适合单个函数 / 方法的安全改写
- `add-method` 对容器和格式风格依赖更强，建议在前两者稳定后启用

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `action` | String | yes | patch action 名称 |

## Flags

| Long | Type | Default | Description |
|---|---|---|---|
| `--lang` | Enum(rust,ts,js,tsx,jsx,go,auto) | auto | 指定语言 |
| `--in` | String | | 目标容器名称，如类、结构体、impl、模块 |
| `--symbol` | String | | 目标符号名称，如函数、方法、类型 |
| `--before` | String | | 在指定成员前插入 |
| `--after` | String | | 在指定成员后插入 |
| `--position` | Enum(start,end,auto) | auto | 容器内插入位置 |
| `--from` | Path | | 从文件读取要插入 / 替换的内容 |
| `--content` | String | | 直接提供编辑内容 |
| `--stdin` | Bool | false | 从 stdin 读取编辑内容 |
| `--dry-run` | Bool | false | 只输出 edit plan，不实际修改文件 |

输入约束：

- `--content`、`--from`、`--stdin` 三者互斥
- `add-method` / `add-member` 通常需要 `--in`
- `replace-body` / `rename-symbol` 通常需要 `--symbol`

## Action Semantics

### `add-import`

```text
ast patch add-import --name <string> --lang <lang> [--path <glob>] [--dry-run]
```

在现有 import/use/import block 中插入新的导入，或在约定位置创建导入段。

### `replace-body`

```text
ast patch replace-body --symbol <string> --lang <lang> (--content <string> | --from <path> | --stdin) [--dry-run]
```

替换指定函数 / 方法体，不改变签名。

### `add-method`

```text
ast patch add-method --in <container> --lang <lang> (--content <string> | --from <path> | --stdin) [--before <name> | --after <name> | --position <start|end|auto>] [--dry-run]
```

在类、结构体、impl block、type body 等容器内插入一个方法定义。

### `add-member`

```text
ast patch add-member --in <container> --lang <lang> (--content <string> | --from <path> | --stdin) [--dry-run]
```

在类、结构体、interface、type literal 等容器中添加成员。

### `rename-symbol`

```text
ast patch rename-symbol --symbol <old> --to <new> --lang <lang> [--path <glob>] [--dry-run]
```

受限范围内重命名符号。首发建议仅支持单文件或结构锚点唯一的场景，不承诺跨文件完整语义重命名。

## Output

### Text (`--dry-run`)
```text
[dry-run] ast patch add-method
  file: src/parser.rs
  anchor: impl Parser
  position: end
  edits:
    insert at line 88
  lines_inserted: 7
  confidence: best_effort
```

### Text (applied)
```text
ast patch add-import applied
  file: src/main.rs
  anchor: import block
  lines_inserted: 1
  confidence: exact
```

### JSON
```json
{
  "action": "add-method",
  "applied": false,
  "dry_run": true,
  "plan": {
    "path": "src/parser.rs",
    "anchor_kind": "impl",
    "anchor_name": "Parser",
    "lines_removed": 0,
    "lines_inserted": 7,
    "confidence": "best_effort",
    "edits": [
      {"action": "insert", "line": 88, "content": "fn parse_expr(...) { ... }\n"}
    ]
  }
}
```

### XML
```xml
<result action="add-method" applied="false" dry_run="true">
  <plan path="src/parser.rs" anchor_kind="impl" anchor_name="Parser" lines_removed="0" lines_inserted="7" confidence="best_effort">
    <edit action="insert" line="88"/>
  </plan>
</result>
```

## Examples

```bash
ast patch add-import --name serde_json --lang rust
ast patch add-import --name React --lang ts --dry-run

ast patch replace-body --symbol parse --lang rust --from snippets/new_body.rs
cat new_body.txt | ast patch replace-body --symbol parse --lang rust --stdin

ast patch add-method --in Parser --lang rust --from snippets/parse_expr.rs --dry-run
ast patch add-member --in UserService --lang ts --content "private logger = createLogger();"

ast patch rename-symbol --symbol old_name --to new_name --lang go --dry-run
```

## Error Cases

```text
error: ast patch requires a unique structural anchor
  action: add-method
  container: Parser
  matches: 2
  hint: narrow by --path or use a more specific container name
```

```text
error: patch action is not supported for this language
  language: go
  action: add-method
  supported: add-import, replace-body
```

```text
error: conflicting content sources
  got: --content and --stdin
  hint: choose exactly one of --content, --from, --stdin
```

## Design Boundaries

- `ast patch` 不是完整 AST rewrite engine
- 不首发承诺格式保持、import 自动排序、注释精确保留等复杂特性
- 歧义时必须失败，而不是猜测锚点
- 所有落盘仍应走统一编辑基础设施，享受 `undo`、VCS、audit、`apply-edits` 的一致语义

## Relation To Other Commands

- `ast find` / `ast outline`：用于定位和理解结构
- `replace` / `insert` / `patch`：最终的文本编辑原语
- `apply-edits`：适合作为 `ast patch --dry-run` 输出计划的执行载体
- `undo`：用于回滚已应用的结构化编辑

## Implementation Notes

- 规划详见 `doc/plan_semantic.md`
- 推荐命令入口：`src/builtins/ast.rs`
- 推荐核心模块：`src/ast/patch.rs`
- 流程：解析 AST → 定位唯一锚点 → 生成 edit plan → 校验 → 交给文本编辑层执行
- 首批优先级建议：`add-import` → `replace-body` → `add-method`