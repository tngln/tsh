# `problems` — 结构化问题流

## Synopsis

```text
problems [subcommand] [args...] [flags]
```

## Description

`problems` 提供统一的问题入口，把外部执行产生的编译错误、lint 警告、测试失败收敛为稳定、可过滤、低上下文的结构化问题流。

设计目标：

- 默认返回 actionable problems，而不是整段原始日志
- 统一不同工具的输出模型
- 保留原始出处，必要时可回溯到 `run` / `wait` / `parallel` 的执行记录

首发优先支持的来源：

- `rustc`
- `cargo check`
- `cargo clippy`
- `cargo test`

## 子命令

### `problems`

```text
problems [flags]
```

显示当前问题摘要，按 severity 和 tool 聚合。

### `problems list`

```text
problems list [flags]
```

列出当前问题。

| Long | Type | Default | Description |
|---|---|---|---|
| `--path` | Glob | | 按文件路径过滤 |
| `--tool` | String | | 按工具过滤，如 `rustc`, `clippy` |
| `--severity` | Enum(error,warning,info) | | 按严重级别过滤 |
| `--limit` | Int | | 最多显示条数 |

### `problems show`

```text
problems show <id:Int>
```

显示单条问题详情，包括源工具、span、snippet、hint 和关联的执行来源。

### `problems clear`

```text
problems clear [flags]
```

清空缓存的问题视图，不删除审计日志或原始执行记录。

| Long | Type | Default | Description |
|---|---|---|---|
| `--tool` | String | | 仅清理某个工具的缓存问题 |

## Unified Problem Schema

每条问题建议包含以下字段：

| Field | Description |
|---|---|
| `id` | 稳定问题 id（会话内） |
| `tool` | 来源工具 |
| `severity` | `error` / `warning` / `info` |
| `message` | 主要问题描述 |
| `path` | 工作区相对路径 |
| `line` | 行号 |
| `column` | 列号 |
| `code` | 工具错误码，如 clippy lint id |
| `snippet` | 相关代码片段 |
| `hint` | 修复建议 |
| `source_run_id` | 关联的执行记录 id |

## Output

### Text (summary)
```text
problems: 3 errors, 2 warnings
  rustc: 2 errors
  clippy: 1 error, 2 warnings
```

### Text (list)
```text
#12  error    src/parser.rs:42:17   expected `;`
#13  warning  src/main.rs:8:5       unused import: `Shell`
```

### Text (show)
```text
#12  error  rustc
src/parser.rs:42:17

expected `;`

    40 |     let value = parse_expr()
    41 |     return value
    42 | }

hint: add `;` after the expression or return it explicitly
source_run_id: run-20260317-103005-1
```

### JSON
```json
{
  "items": [
    {
      "id": 12,
      "tool": "rustc",
      "severity": "error",
      "path": "src/parser.rs",
      "line": 42,
      "column": 17,
      "message": "expected `;`",
      "code": null,
      "snippet": "return value",
      "hint": "add `;` after the expression or return it explicitly",
      "source_run_id": "run-20260317-103005-1"
    }
  ]
}
```

### XML
```xml
<result>
  <items>
    <item id="12" tool="rustc" severity="error" path="src/parser.rs" line="42" column="17">
      <message>expected `;`</message>
      <snippet>return value</snippet>
      <hint>add `;` after the expression or return it explicitly</hint>
      <source_run_id>run-20260317-103005-1</source_run_id>
    </item>
  </items>
</result>
```

## Examples

```bash
run cargo check
problems
problems list --severity error
problems list --path "src/**/*.rs" --tool rustc
problems show 12
problems clear --tool clippy
```

## Integration Flow

典型流转：

1. `run cargo check`
2. 自动提取结构化问题
3. `problems list`
4. `problems show <id>`
5. `outline` / `ast outline` / `read` 进一步定位上下文
6. `replace` / `patch` 修复

## Implementation Notes

- Phase 12 新增命令
- 推荐命令实现：`src/builtins/diagnostics.rs`
- 推荐核心模块：`src/diagnostics.rs`
- `run` / `wait` / `parallel` 完成后触发已知工具输出解析
- 只清理缓存视图，不删除审计日志
- 后续可扩展到 `tsc`, `eslint` 等工具，但不影响首发 schema