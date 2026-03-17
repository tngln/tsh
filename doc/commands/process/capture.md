# `capture` — 捕获命令输出

## Synopsis

```
capture <program:String> [args:String...] [flags]
```

## Description

类似 `run` 但专注于返回 stdout 内容，简化后处理。适合需要将外部命令输出嵌入其他操作的场景。

默认只返回 stdout（不含 stderr），可选 `--split-lines` 按行分割，`--trim` 去除首尾空白。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `program` | String | yes | 程序名 |
| `args` | String... | no | 程序参数 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--timeout` | Duration | 30s | 超时时间 |
| | `--split-lines` | Bool | false | 按行分割输出为数组 |
| | `--trim` | Bool | false | 去除首尾空白 |

## Output

### Text
```
(直接输出 stdout 内容)
```

### JSON（默认）
```json
{"stdout": "output text here\n"}
```

### JSON (--split-lines)
```json
{"lines": ["line 1", "line 2", "line 3"]}
```

### XML
```xml
<result>
  <stdout>output text here</stdout>
</result>
```

## Examples

```bash
capture rustc --version
capture cargo metadata --format-version=1 --trim
capture git log --oneline -5 --split-lines --json
```

## Implementation Notes

- Phase 11.2 新增命令
- 实现在 `src/builtins/process.rs`
- 内部复用 `run` 的执行逻辑，但简化输出
- 策略检查同 `run`
