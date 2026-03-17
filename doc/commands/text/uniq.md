# `uniq` — 去除相邻重复行

## Synopsis

```text
uniq [path:Path] [flags]
```

## Description

移除相邻重复行。可从文件读取，也可从 stdin/管道读取。

- 有 `path` 时读取文件
- 无 `path` 时消费 stdin
- 若需要全局去重，先配合 `sort`
- 仅支持 UTF-8 文本；非 UTF-8 直接报错

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path | no | 输入文件路径；省略时从 stdin 读取 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-c` | `--count` | Bool | false | 在行前显示重复次数 |
| `-d` | `--repeated` | Bool | false | 仅输出重复项 |
| `-i` | `--ignore-case` | Bool | false | 忽略大小写比较 |
| | `--limit` | Int | 无 | 仅输出前 N 行 |

## Output

### Text
```text
apple
banana
cherry
```

### Text (`-c`)
```text
3 apple
1 banana
2 cherry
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
uniq names.txt
cat names.txt | uniq -c
sort names.txt | uniq -d
```

## Implementation Notes

- Phase 5.8 新增命令
- 推荐实现在 `src/builtins/text.rs`
- 逐行流式处理，保证大文件可控内存占用
