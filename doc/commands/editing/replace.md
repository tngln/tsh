# `replace` — 替换文件中的行

## Synopsis

```
replace <path:Path> <start:Int> <end:Int> [content:String] [flags]
```

## Description

替换文件中 start 到 end 行（1-indexed, inclusive）的内容为 content。这是 AI Agent 最核心的精确编辑命令之一。

- 行号从 1 开始
- start 和 end 都是 inclusive
- 替换前自动备份旧内容到 undo 栈
- `--dry-run` 可预览变更而不实际修改文件
- 支持 `--stdin` 和 heredoc 输入内容
- 文本内容仅支持 UTF-8；非 UTF-8 输入直接报错

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path | yes | 目标文件路径 |
| `start` | Int | yes | 起始行号（1-indexed, inclusive） |
| `end` | Int | yes | 结束行号（1-indexed, inclusive） |
| `content` | String | no | 替换内容（可改用 `--stdin` 或 heredoc） |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--dry-run` | Bool | false | 预览变更，不实际修改文件 |
| | `--stdin` | Bool | false | 从管道/stdin 读取替换内容 |

## Output

### Text
```
replaced src/main.rs lines 10-15 (6 lines removed, 2 lines inserted, 42 total)
```

### Text (--dry-run)
```
[dry-run] would replace src/main.rs lines 10-15
  - removed 6 lines
  + inserted 2 lines
  = 42 total lines
```

### JSON
```json
{"path": "src/main.rs", "action": "replace", "lines_removed": 6, "lines_inserted": 2, "total_lines": 42}
```

### XML
```xml
<result>
  <edit path="src/main.rs" action="replace" lines_removed="6" lines_inserted="2" total_lines="42"/>
</result>
```

## Examples

```bash
replace src/main.rs 10 15 "fn main() {\n    println!(\"hello\");\n}"
replace src/lib.rs 1 1 "// new header" --dry-run
echo "fn main() {}" | replace src/main.rs 10 12 --stdin
replace src/main.rs 10 12 <<EOF
fn main() {
  println!("hello from heredoc");
}
EOF
```

## Error Cases

```
error: line range out of bounds
  file: src/main.rs (45 lines)
  range: 10..50
  hint: end must be <= 45
```

## Implementation Notes

- Phase 2.1 新增命令
- 实现在 `src/builtins/edit.rs`
- 替换前将旧文件内容压入 undo 栈（每文件一级）
- 路径验证通过 `CapabilityPolicy`（必须在 writable 路径内）
- `content` / `--stdin` / heredoc 三种输入方式互斥解析
- 内容中的 `\n` 在 inline 模式下由 parser 转义处理
- 非 UTF-8 输入返回 `InvalidEncoding` 错误
