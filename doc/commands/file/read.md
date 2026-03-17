# `read` — 按行范围读取文件

## Synopsis

```
read <path:Path> [start:Int] [end:Int]
```

## Description

读取文件指定行范围，默认带行号输出。AI Agent 最常用的文件读取命令。

- 无 start/end 时输出全文
- 只有 start 时输出从 start 到文件末尾
- 行号 1-indexed

与 `cat` 的区别：`read` 专为 AI 精确读取设计，默认带行号，支持行范围。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path | yes | 文件路径 |
| `start` | Int | no | 起始行号（1-indexed），默认 1 |
| `end` | Int | no | 结束行号（inclusive），默认文件末尾 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-n` | `--line-number` | Bool | **true** | 显示行号（AI 默认开启） |
| `-N` | `--no-line-number` | Bool | false | 关闭行号 |

## Output

### Text
```
 10 │ fn main() {
 11 │     let shell = Shell::new();
 12 │     shell.run();
 13 │ }
```

### JSON
```json
{
  "path": "src/main.rs",
  "start": 10,
  "end": 13,
  "total_lines": 45,
  "lines": [
    {"number": 10, "content": "fn main() {"},
    {"number": 11, "content": "    let shell = Shell::new();"},
    {"number": 12, "content": "    shell.run();"},
    {"number": 13, "content": "}"}
  ]
}
```

### XML
```xml
<result>
  <file path="src/main.rs" start="10" end="13" total_lines="45">
    <line number="10">fn main() {</line>
    <line number="11">    let shell = Shell::new();</line>
    <line number="12">    shell.run();</line>
    <line number="13">}</line>
  </file>
</result>
```

## Examples

```bash
read src/main.rs
read src/main.rs 10 20
read src/main.rs 10
read src/main.rs 1 5 --json
```

## Implementation Notes

- 现有实现在 `src/builtins.rs`，迁移至 `src/builtins/text.rs`
- 行号默认开启是 AI-specific 设计决策
- 路径验证通过 `CapabilityPolicy`
