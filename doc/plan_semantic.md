# Plan: Semantic / AST Search For tsh

**TL;DR**: 为 tsh 增加一套独立于 `grep` 的结构化搜索能力，面向 AI Agent 提供基于 AST 的 Best Effort Search。首发采用 **高级 DSL + raw tree-sitter query 双模式**，优先支持 **Rust、TypeScript/JavaScript、Go**。目标不是完整语义分析器，也不是 LSP 替代品，而是在明确能力边界的前提下，稳定支持“找定义”“列成员”“查调用”“结构筛选”等高频任务。

---

## Why A Separate Plan

现有 [doc/plan.md](c:/Projects/tsh/doc/plan.md) 中的搜索能力以 `grep`/`find`/`tree`/`diff` 为核心，属于：

- **文本搜索**: `grep`
- **文件系统搜索**: `find`
- **目录结构浏览**: `tree`
- **文本差异比较**: `diff`

AST 搜索与上述能力的语义不同：

- 它依赖 **语言解析器**，不是纯文本扫描
- 它返回的是 **结构化节点 / 符号信息**，不是普通匹配行
- 它天然存在 **语言差异与精度边界**

因此不建议把 AST 搜索做成 `grep --ast` 或 `grep --semantic` 的附属模式，而应设计为一个 **独立命令面**。

---

## Product Goal

为 AI Agent 提供以下能力：

1. 寻找某个函数、方法、类、结构体、变量、常量、类型的定义
2. 列举某个类、结构体、接口、impl block 的所有成员
3. 快速获取文件或模块的结构概要，作为 `read` 之前的低上下文入口
4. 列举函数参数、返回类型、导入项等结构信息
5. 基于结构查调用点、查特定语法模式
6. 在支持语言范围内，提供 raw AST query 入口，允许专家用户直接写 query

非目标：

1. 不承诺完整跨文件符号解析
2. 不承诺 LSP 级“引用查找”精度
3. 不承诺复杂类型推断
4. 不在首发阶段做 data-flow / taint / whole-program analysis

---

## Design Principles

### 1. Text Search And Structural Search Must Be Separate

- `grep` 继续负责文本匹配
- AST 搜索单独命名和输出，避免 CLI 语义混乱
- 用户一眼就能区分：是在搜“文本”，还是在搜“代码结构”

### 2. Best Effort Must Be Explicit

- 对不同语言的能力不做虚假统一承诺
- 输出里明确标记 `exact` / `best_effort` / `degraded`
- 遇到不支持的结构或语言，返回明确错误或降级标记，而不是静默给出不可靠结果

### 3. DSL First, Raw Query Second

- 大多数用户不应该被迫学习 tree-sitter query 语法
- 高级 DSL 优先覆盖高频任务
- 同时保留 raw query 模式，给专家用户完整表达力

### 4. Normalize Across Languages

- 不同语言的 AST 节点名不同，但对用户暴露统一的“符号种类”
- 例如 `function_item`、`function_declaration`、`method_declaration` 最终映射到统一的 `function` / `method`

---

## Proposed Command Surface

建议主命令名使用：

```bash
ast
```

原因：

- 比 `query` 更具体，语义更清楚
- 不与未来更宽泛的 semantic search / index search 混淆
- 与 `grep`、`find` 一样短，符合已有 CLI 风格

首发子命令建议：

```bash
ast find
ast list
ast outline
ast query
ast langs
```

说明：

- `ast find` — 找定义、调用、引用、导入等“匹配点”
- `ast list` — 列举某个结构内部的成员
- `ast outline` — 输出文件 / 模块的 top-level 符号概要
- `ast query` — 直接执行 raw tree-sitter query
- `ast langs` — 列出当前支持的语言与能力矩阵

在搜索稳定后，下一批最值得增加的结构化编辑入口是：

```bash
ast patch
```

其定位不是替代 `replace` / `insert` / `patch`，而是把“先找结构，再算行号，再做文本编辑”的多步流程压缩为一个低歧义操作。

后续可考虑：

```bash
ast explain
ast stats
ast index
```

但不建议进入首发范围。

---

## User-Facing Syntax

### Mode A: High-Level DSL

这是默认入口，面向日常使用场景。

#### Find definitions

```bash
ast find def --name parse --lang rust
ast find def --kind function --name parse --lang rust
ast find def --kind variable --name CONFIG --lang rust
ast find def --kind class --name UserService --lang ts
```

#### Find calls / references

```bash
ast find call --name println --lang rust
ast find refs --name parse --lang rust
ast find import --name serde_json --lang rust
ast outline src/parser.rs --lang rust
```

说明：

- `refs` 在首发阶段仅定义为 **语法级 best effort**
- 不承诺完整跨文件 / 跨模块 / 类型驱动引用精度

#### List members

```bash
ast list members --in Parser --lang rust
ast list members --in UserService --lang ts
ast list methods --in Reader --lang go
ast list params --of parse --lang rust
ast list imports --lang go
```

#### Structure outline

```bash
ast outline src/parser.rs --lang rust
ast outline src/**/*.ts --kinds class,function
ast outline --path "src/**/*.go" --lang auto
```

说明：

- `ast outline` 是 `read` 之前的低成本探查入口
- 默认只返回 top-level symbol，避免把整棵 AST 展开到上下文中
- 其目标是“先知道文件里有什么”，而不是立即做复杂匹配

#### Structured patching

```bash
ast patch add-method --in Parser --lang rust --from file:method.rs
ast patch add-member --in UserService --lang ts --content "private logger = createLogger();"
ast patch replace-body --symbol parse --lang rust --stdin
ast patch add-import --name serde_json --lang rust
ast patch rename-symbol --from old_name --to new_name --lang go
```

说明：

- `ast patch` 用结构化定位替代手工算行号
- 默认仍然落到文本编辑层执行，AST 负责“找锚点 + 校验结构 + 生成编辑计划”
- 所有变更仍应与现有 `undo` / `apply-edits` / VCS / audit 保持一致
- 当结构定位不稳定或有歧义时，必须失败并返回明确错误，而不是猜测插入点

### Mode B: Raw tree-sitter query

给专家用户直接写 query：

```bash
ast query --lang rust "(function_item name: (identifier) @name)"
ast query --lang ts "(class_declaration name: (type_identifier) @class)"
ast query --lang go "(method_declaration name: (field_identifier) @method)"
```

raw 模式的目标不是友好，而是完整表达能力。

---

## Unified Argument Model

现有 [doc/commands/_types.md](c:/Projects/tsh/doc/commands/_types.md) 已有：

- `String`
- `Int`
- `Bool`
- `Path`
- `Glob`
- `Regex`
- `Enum(...)`
- `Duration`
- `Size`
- `Ref`

AST 搜索不必强行新增底层类型，可以优先复用现有类型系统：

| 参数 | 推荐类型 | 说明 |
|---|---|---|
| `--lang` | `Enum(rust,ts,js,tsx,jsx,go,auto)` | 语言选择 |
| `--kind` | `Enum(function,method,class,struct,enum,interface,variable,const,type,import,call)` | 统一符号种类 |
| `--name` | `String` | 精确名称匹配 |
| `--name-regex` | `Regex` | 名称正则 |
| `--path` | `Glob` | 文件范围过滤 |
| `--limit` | `Int` | 限制返回条数 |
| `--query` | `String` | raw query 字符串 |

如后续要在 help 中更精确描述，也可以增加一组语义层枚举约定，而不改 `ArgType` 基本集合。

---

## Recommended Signatures

### `ast find`

```text
ast find <target:String> [flags]
```

其中 `<target>` 允许值：

- `def`
- `call`
- `refs`
- `import`

核心 flag：

```text
--lang <rust|ts|js|tsx|jsx|go|auto>
--kind <function|method|class|struct|enum|interface|variable|const|type|import|call>
--name <string>
--name-regex <regex>
--path <glob>
--limit <int>
--captures
```

### `ast list`

```text
ast list <target:String> [flags]
```

其中 `<target>` 允许值：

- `members`
- `methods`
- `params`
- `imports`

核心 flag：

```text
--in <string>
--of <string>
--lang <rust|ts|js|tsx|jsx|go|auto>
--path <glob>
--limit <int>
```

### `ast query`

```text
ast query <query:String> [flags]
```

核心 flag：

```text
--lang <rust|ts|js|tsx|jsx|go>
--path <glob>
--captures
--limit <int>
```

### `ast patch`

```text
ast patch <action:String> [flags]
```

建议首发 action：

- `add-method`
- `add-member`
- `replace-body`
- `add-import`
- `rename-symbol`

核心 flag：

```text
--lang <rust|ts|js|tsx|jsx|go|auto>
--in <string>
--symbol <string>
--from <path>
--content <string>
--stdin
--before <string>
--after <string>
--position <start|end|auto>
--dry-run
```

设计约束：

- `--content`、`--from`、`--stdin` 三者互斥
- 默认优先使用结构锚点（例如类、impl、模块、import block）
- 失败时输出“未找到唯一锚点”或“语言暂不支持该 patch action”

### `ast outline`

```text
ast outline <path:String> [flags]
```

核心 flag：

```text
--lang <rust|ts|js|tsx|jsx|go|auto>
--kinds <csv>
--include-nested
--limit <int>
```

### `ast langs`

```text
ast langs
```

输出当前支持语言及每种语言已实现能力矩阵。

---

## Examples

### High-Level DSL Examples

```bash
ast find def --kind function --name parse --lang rust
ast find def --kind class --name UserService --lang ts
ast find call --name println --lang rust --path "src/**/*.rs"
ast list members --in Parser --lang rust
ast list methods --in Reader --lang go
ast list params --of parse --lang rust
ast outline src/parser.rs --lang rust
```

### Raw Query Examples

```bash
ast query --lang rust "(function_item name: (identifier) @name)"
ast query --lang ts "(class_declaration name: (type_identifier) @class)"
ast query --lang go "(import_spec path: (interpreted_string_literal) @path)"

ast patch add-method --in Parser --lang rust --from snippets/parse_expr.rs
ast patch add-import --name serde_json --lang rust --dry-run
```

---

## Output Model

沿用 tsh 现有 Text / JSON / XML 输出协议。

### Text Output

定义查找：

```text
src/parser.rs:8:1  function  parse
src/parser.rs:42:1 method    parse_expr   parent=Parser
```

成员枚举：

```text
Parser
  - new              method   src/parser.rs:8
  - parse            method   src/parser.rs:15
  - parse_expr       method   src/parser.rs:42
```

结构概要：

```text
src/parser.rs
  8   function  parse
  42  method    parse_expr   parent=Parser
  88  struct    Parser
```

### JSON Output

建议统一结构：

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

### XML Output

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

### Required Fields

建议每条 match 至少包含：

1. `path`
2. `language`
3. `match_kind`
4. `node_kind`
5. `start_line`
6. `start_col`
7. `end_line`
8. `end_col`
9. `confidence`

可选字段：

1. `name`
2. `parent_name`
3. `snippet`
4. `captures`
5. `signature`
6. `visibility`
7. `container_kind`

---

## Best Effort Contract

这一部分必须写清楚，否则用户会把 AST 搜索误解为“完整语义搜索”。

### Confidence Levels

| Value | Meaning |
|---|---|
| `exact` | 当前语言和查询类型已被明确实现，结果由真实 AST 结构稳定支持 |
| `best_effort` | 查询命中建立在语法结构提取上，不承诺完整符号解析 |
| `degraded` | 当前语言/查询组合只能部分支持，结果可能缺字段或缺召回 |

### Required Behavior

1. 若语言已支持 parser 且查询类型已实现，返回 `exact` 或 `best_effort`
2. 若语言支持 parser 但当前查询只做了部分实现，返回 `degraded`
3. 若语言不支持，返回明确错误：`unsupported language`
4. 不允许静默降级为纯文本 grep 结果
5. `refs` 首发只做语法级 best effort，不宣称“完整引用查找”

### Example Errors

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

---

## Language Scope

首发建议：

1. **Rust**
2. **TypeScript / JavaScript**
3. **Go**

原因：

- 与当前项目技术栈直接相关的是 Rust
- TS/JS 与 Go 是高频代码搜索场景
- tree-sitter 生态成熟

语言识别方式：

| 扩展名 | 语言 |
|---|---|
| `.rs` | rust |
| `.ts` | ts |
| `.tsx` | tsx |
| `.js` | js |
| `.jsx` | jsx |
| `.go` | go |

`--lang auto` 时：

- 根据文件扩展名自动选择 parser
- 若 `--path` 同时匹配多种语言文件，则按文件逐个使用对应 parser

---

## Capability Matrix

首发必须显式暴露能力矩阵，避免用户把 `ast` 误解为完整语义引擎。

| Language | `find def` | `list members` | `list params` | `outline` | `find call` | `find refs` | `raw query` | `patch add-method` | `patch add-import` | `patch replace-body` |
|---|---|---|---|---|---|---|---|---|---|---|
| Rust | exact | exact | exact | exact | best_effort | deferred | exact | best_effort | exact | best_effort |
| TypeScript / JavaScript | exact | exact | exact | exact | best_effort | deferred | exact | best_effort | exact | best_effort |
| Go | exact | exact | exact | exact | best_effort | deferred | exact | deferred | exact | best_effort |

说明：

- `deferred` 表示首发不承诺实现
- `best_effort` 表示结果建立在语法结构匹配上，不承诺完整符号解析
- `ast langs` 需要把这张矩阵以 Text / JSON / XML 暴露出来

对 `ast patch` 来说：

- `exact` 表示锚点规则稳定、输出布局约定清晰
- `best_effort` 表示能定位主要结构，但格式化、排序或局部风格保留可能不完全精确
- `deferred` 表示该语言暂不提供该类结构化编辑入口

---

## Internal Representation

建议设计统一的中间表示（IR），避免 DSL 和 raw query 各走一套执行逻辑。

```rust
enum SemanticQuery {
    Find {
        target: FindTarget,
        kind: Option<SymbolKind>,
        name: Option<String>,
        name_regex: Option<Regex>,
        path_glob: Option<String>,
        limit: Option<usize>,
    },
    List {
        target: ListTarget,
        container: Option<String>,
        subject: Option<String>,
        path_glob: Option<String>,
        limit: Option<usize>,
    },
    Raw {
        language: Language,
        query: String,
        path_glob: Option<String>,
        limit: Option<usize>,
    },
    Patch {
      action: PatchAction,
      language: Language,
      container: Option<String>,
      symbol: Option<String>,
      anchor_before: Option<String>,
      anchor_after: Option<String>,
      position: Option<PatchPosition>,
      content_source: PatchContentSource,
      dry_run: bool,
    },
}
```

统一结果模型：

```rust
struct SemanticMatch {
    path: String,
    language: Language,
    match_kind: MatchKind,
    node_kind: SymbolKind,
    name: Option<String>,
    parent_name: Option<String>,
    start_line: usize,
    start_col: usize,
    end_line: usize,
    end_col: usize,
    snippet: Option<String>,
    captures: BTreeMap<String, String>,
    confidence: Confidence,
}
```

结构化编辑计划建议独立建模：

```rust
struct SemanticEditPlan {
  path: String,
  action: PatchAction,
  anchor_kind: String,
  anchor_name: Option<String>,
  lines_removed: usize,
  lines_inserted: usize,
  edits: Vec<TextEdit>,
  confidence: Confidence,
}
```

---

## Implementation Strategy

### Layer 1: Parser Registry

职责：

- 根据扩展名识别语言
- 为每种语言注册 tree-sitter parser
- 暴露统一 `parse(file)` 接口

建议依赖：

- `tree-sitter`
- `tree-sitter-rust`
- `tree-sitter-javascript`
- `tree-sitter-typescript`
- `tree-sitter-go`

### Layer 2: Symbol Extractors

职责：

- 从 parse tree 中提取统一“符号”信息
- 为不同语言实现自己的映射器

例如：

- Rust: function item / impl item / struct / enum / use declaration
- TS/JS: function declaration / method definition / class declaration / import
- Go: function declaration / method declaration / type spec / import spec

这一层的目标不是“任意 AST 节点查询”，而是把常见结构抽成统一模型。

### Layer 3: DSL Compiler

职责：

- 将 `ast find def --kind function --name parse --lang rust` 编译为 IR
- 做参数合法性校验
- 做默认值补全

### Layer 4: Raw Query Executor

职责：

- 接收 tree-sitter query 字符串
- 执行 capture 收集
- 转换为统一的 `SemanticMatch`

### Layer 4.5: Patch Planner

职责：

- 基于 AST 定位结构锚点
- 将 `add-method` / `replace-body` / `add-import` 等 action 编译为文本编辑计划
- 在真正写文件前做唯一性校验、位置校验和 dry-run 输出

核心思想：

- **AST 用于定位与校验**
- **文本编辑层用于落盘**

这样可以复用现有 `replace` / `insert` / `apply-edits` / `undo` 能力，避免做一个独立的“AST 重写器”。

### Layer 5: Output And Help

职责：

- 输出 Text / JSON / XML
- 接入 `help ast` / `help ast find` / `help ast query`
- 提供各语言示例

### Layer 6: Diagnostics Integration

职责：

- 当 `problems show` 指向某个 span 时，可用 AST 提供更稳定的节点摘要
- `ast outline` 作为 diagnostics triage 前的探查入口
- 后续可让 `problems` 与 `ast find def` / `ast list members` 串联，但不强绑定在首发中

### Layer 7: Edit Integration

职责：

- 将 `ast patch` 生成的 `SemanticEditPlan` 交给现有文本编辑层执行
- 与 `undo`、`apply-edits`、VCS、audit 保持统一语义
- `--dry-run` 时只输出 edit plan，不写文件

---

## Why Tree-sitter

tree-sitter 适合作为首发基础设施，原因：

1. 跨语言 parser 生态成熟
2. query 语法稳定，适合 raw expert mode
3. 解析速度快，适合命令行工具
4. 可增量扩展支持语言

但它不是完整语义引擎，因此：

- “定义查找”适合做
- “列成员”适合做
- “简单调用查找”适合做
- “完整引用查找 / 类型驱动解析”不适合过度承诺

---

## Relation To Existing Commands

### `grep`

- `grep` 负责文本匹配
- `ast` 负责结构匹配
- 两者都属于搜索，但心智模型不同

### `find`

- `find` 用于缩小文件集合
- `ast` 用于在文件内容结构上匹配

### `tree`

- `tree` 提供目录视图
- 后续可考虑 `ast list members` 输出结构树，但不是首发重点

### `help`

- `help ast` 应输出 DSL 说明和 raw query 示例
- `help ast --json` 应暴露 AST 命令 schema

### `problems`

- `problems` 提供结构化错误入口
- AST 能力不直接替代 diagnostics，而是为 diagnostics 提供更低歧义的上下文定位
- 典型流转：`problems list` → `ast outline` → `ast find def` / `read`

### `replace` / `insert` / `patch`

- 这些仍然是最终的文本编辑基础设施
- `ast patch` 不是平行重写一套落盘能力，而是 AST 驱动的编辑计划生成器
- 典型流转：`ast patch --dry-run` → 审核 edit plan → 执行文本 edits

---

## Necessary / Useful / Out Of Scope

### Necessary Now

以下能力构成最小闭环，缺失后 AI 会明显更慢、更费上下文：

1. `ast outline` — 在读文件前先看结构概要
2. `ast find def` — 定位定义
3. `ast list members` / `ast list params` — 获取局部结构
4. `ast langs` — 暴露能力矩阵和支持边界
5. 与 `problems` 的低耦合衔接 — diagnostics triage 时可快速拿到结构信息

### Newly Attractive After Search Stabilizes

当 `ast find` / `ast list` / `outline` 稳定之后，最值得追加的是：

1. `ast patch add-method`
2. `ast patch add-import`
3. `ast patch replace-body`

原因：

- 它们直接压缩了 AI 最常见的多步工作流
- 显著减少“读文件找位置 + 算行号 + 猜缩进”的上下文消耗
- 比通用文本 patch 更少歧义

### Very Useful Later

这些能力有价值，但不应拖慢首发：

1. `ast find call`
2. `ast find refs` 的更强版本
3. 缓存索引 / 增量解析
4. 命名查询模板 / presets
5. `grep` 与 `ast` 的混合过滤
6. `ast patch rename-symbol` 的跨文件增强版本
7. `ast patch move-symbol` / `extract-method` / `wrap-with` 等高阶重构

### Out Of Scope For tsh Core

以下方向容易让 tsh 从 Tool Use Shell 失焦：

1. 完整 LSP 替代品
2. 完整跨仓库语义图谱
3. data-flow / taint / whole-program analysis 首发内建
4. 为每种语言生态再包一层专用 IDE 式工作台
5. 首发即做任意 AST rewrite / pretty-printer / formatting-preserving compiler pipeline

原则：只有当某项能力能明显 **减少上下文消耗**、**降低歧义**、**且属于稳定高频动作** 时，才应该进入 tsh 核心。

---

## Suggested Phase Plan

### Phase S1: Minimal Structural Search

首发只做：

1. `ast find def`
2. `ast list members`
3. `ast list params`
4. `ast outline`
5. `ast query`
6. `ast langs`

支持语言：

1. Rust
2. TypeScript / JavaScript
3. Go

### Phase S2: Broader Symbol Coverage

补充：

1. `ast find call`
2. `ast list imports`
3. 更完整的 kind 支持
4. 更好的 `parent_name` / `signature` 提取
5. `ast patch add-import`
6. `ast patch replace-body`

### Phase S3: Better Best-Effort Refs

补充：

1. `ast find refs`
2. 文件内引用 heuristics
3. 局部作用域信息
4. `ast patch add-method`
5. `ast patch rename-symbol`（单文件 / 受限范围）

### Phase S4: Optional Hybrid Search

后续可考虑：

1. `grep` 与 `ast` 组合过滤
2. 基于 cached index 的加速
3. 与外部 LSP 的策略化集成

但这些不进入当前主线。

---

## Suggested Relevant Files

若未来实现，建议新增：

- `src/ast/mod.rs` — AST 搜索核心入口
- `src/ast/lang.rs` — 语言枚举、扩展名识别、parser 注册
- `src/ast/query.rs` — DSL → IR 编译
- `src/ast/extract.rs` — 通用符号抽取接口
- `src/ast/patch.rs` — 结构化编辑计划生成
- `src/ast/rust.rs` — Rust 符号抽取与 query 支持
- `src/ast/ts.rs` — TypeScript / JavaScript 支持
- `src/ast/go.rs` — Go 支持
- `src/builtins/ast.rs` — `ast` 命令入口

也可将命令实现并入 `src/builtins/search.rs`，但从复杂度看，独立 `ast.rs` 更清晰。

---

## Suggested Dependencies

```toml
tree-sitter = "*"
tree-sitter-rust = "*"
tree-sitter-javascript = "*"
tree-sitter-typescript = "*"
tree-sitter-go = "*"
```

版本号后续在真正实现时再锁定。

---

## Open Questions

1. `ast` 是否需要在首发就支持 `--path` 以外的多文件批处理优化
2. `refs` 是否应推迟到 Phase S3，避免给出过强承诺
3. `SymbolKind` 是否需要拆分 `field` / `property` / `member`
4. 是否要把 `interface`、`trait`、`impl` 暴露为独立 kind，还是先映射为通用容器类型
5. raw query 模式是否允许多模式 query 文件输入，例如 `ast query -f rules.scm`
6. `ast patch add-method` 是否要求输入完整方法体，还是允许模板化生成
7. `ast patch` 的输出是否要包含格式化建议或仅返回 edit plan

当前建议：

- `refs` 延后
- 首发只暴露最稳定的 kind
- raw query 先只支持单条字符串输入
- `ast patch` 先只做“结构锚点稳定、文本落盘可验证”的 action，不做任意重写

---

## Final Recommendation

当前最稳的路线是：

1. 保持 `grep` 为纯文本搜索
2. 新增独立命令 `ast`
3. 采用 **DSL + raw query** 双模式
4. 首发支持 **Rust / TypeScript-JavaScript / Go**
5. 首发只做 **outline、定义查找、成员枚举、参数枚举、raw query**
6. 明确暴露能力矩阵，不夸大 `refs` 等尚未稳定的能力
7. 把 `refs` 和更强语义能力放到后续阶段

当这套搜索能力稳定后，最自然的下一步就是引入 **AST-driven patching**：

1. 先做 `add-import`
2. 再做 `replace-body`
3. 最后做 `add-method`

顺序原因：锚点越简单，结构化编辑越可靠。

这样既能快速覆盖 AI Agent 的高频需求，又不会把 tsh 过早拖入完整语义分析器的复杂度泥潭。