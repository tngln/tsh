# `stat` — 查看文件元数据

## Synopsis

```text
stat <path:Path...> [flags]
```

## Description

输出一个或多个路径的元数据信息，用于 AI Agent 做条件决策。

- 输出字段稳定：`path`, `type`, `size`, `modified`, `readonly`
- 路径输出统一为工作区相对路径

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path... | yes | 要查询的一个或多个路径 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--limit` | Int | 无 | 最多返回 N 条结果 |

## Output

### Text
```text
src/main.rs  file  1240B  2026-03-17T10:30:00Z  readonly=false
```

### JSON
```json
{
  "items": [
    {
      "path": "src/main.rs",
      "type": "file",
      "size": 1240,
      "modified": "2026-03-17T10:30:00Z",
      "readonly": false
    }
  ],
  "truncated": false
}
```

### XML
```xml
<result>
  <items truncated="false">
    <item path="src/main.rs" type="file" size="1240" modified="2026-03-17T10:30:00Z" readonly="false"/>
  </items>
</result>
```

## Examples

```bash
stat src/main.rs
stat src/main.rs Cargo.toml --json
```

## Implementation Notes

- Phase 4 新增命令
- 推荐实现在 `src/builtins/fs.rs`
- 时间统一 ISO-8601 UTC
