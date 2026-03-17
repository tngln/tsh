# `where` — 过滤行流

## Synopsis

```text
where [flags]
```

## Description

用于在管道中筛选输入数据，定位满足条件的行。设计目标是提供固定谓词组合，不引入通用表达式语言。

- 默认消费 stdin/管道输入
- 支持文本行模式和结构化行模式
- 仅支持 UTF-8 文本；非 UTF-8 直接报错

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--contains` | String | | 文本模式：保留包含该子串的行 |
| | `--regex` | Regex | | 文本模式：按正则保留匹配行 |
| | `--field` | String | | 结构化模式：指定字段名 |
| | `--eq` | String | | 结构化模式：字段等于指定值 |
| | `--ne` | String | | 结构化模式：字段不等于指定值 |
| | `--ignore-case` | Bool | false | 文本比较忽略大小写 |
| | `--limit` | Int | 无 | 最多输出 N 行 |

## Output

### Text
```text
src/main.rs:12:TODO: handle error
src/lib.rs:44:TODO: remove temp code
```

### JSON
```json
{"items": ["src/main.rs:12:TODO: handle error"], "truncated": false}
```

### XML
```xml
<result>
  <items truncated="false">
    <item>src/main.rs:12:TODO: handle error</item>
  </items>
</result>
```

## Examples

```bash
grep "TODO" src/ | where --contains "main"
ps-log --json | where --field status --eq fail
problems list --json | where --field severity --eq error --limit 20
```

## Implementation Notes

- Phase 5.8 新增命令
- 推荐实现在 `src/builtins/text.rs`
- 参数约束：`--eq/--ne` 必须与 `--field` 同时使用
