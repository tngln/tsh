# `sort` — 排序文本行

## Synopsis

```text
sort [path:Path] [flags]
```

## Description

对输入行进行排序。可从文件读取，也可从 stdin/管道读取。

- 有 `path` 时读取文件
- 无 `path` 时消费 stdin
- 仅支持 UTF-8 文本；非 UTF-8 直接报错

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path | no | 输入文件路径；省略时从 stdin 读取 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-r` | `--reverse` | Bool | false | 逆序排序 |
| `-n` | `--numeric` | Bool | false | 按数值排序 |
| `-k` | `--key` | Int | 1 | 按第 N 列排序（空白分隔，1-indexed） |
| `-u` | `--unique` | Bool | false | 排序后去重 |
| | `--limit` | Int | 无 | 仅输出前 N 行 |

## Output

### Text
```text
apple
banana
cherry
```

### JSON
```json
{"lines": ["apple", "banana", "cherry"], "truncated": false}
```

### XML
```xml
<result>
  <lines truncated="false">
    <line>apple</line>
    <line>banana</line>
    <line>cherry</line>
  </lines>
</result>
```

## Examples

```bash
sort Cargo.toml
cat words.txt | sort
cat nums.txt | sort -n
grep "TODO" src/ | sort -u --limit 50
```

## Implementation Notes

- Phase 5.8 新增命令
- 推荐实现在 `src/builtins/text.rs`
- 文本行按 `\n` 分割，保留稳定排序行为
