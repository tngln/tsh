# `echo` — 输出文本

## Synopsis

```
echo [text:String...]
```

## Description

将参数拼接后输出到 stdout。参数之间以空格分隔，末尾添加换行符。

- 支持转义序列（在双引号内）：`\n`, `\t`, `\\`, `\r`, `\"`
- 无参数时输出空行

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `text` | String... | no | 要输出的文本片段，可变参数 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-n` | `--no-newline` | Bool | false | 不在末尾添加换行符 |

## Output

### Text
```
hello world
```

### JSON
```json
{"text": "hello world"}
```

### XML
```xml
<result>
  <text>hello world</text>
</result>
```

## Examples

```bash
echo hello world
# hello world

echo -n "no newline"
# no newline(无换行)

echo "line1\nline2"
# line1
# line2
```

## Implementation Notes

- 现有实现在 `src/builtins.rs`，迁移至 `src/builtins/text.rs`
- 转义序列处理复用 Phase 1.5 的 parser 增强
