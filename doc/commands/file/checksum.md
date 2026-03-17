# `checksum` — 计算文件校验和

## Synopsis

```text
checksum <path:Path...> [flags]
```

## Description

计算一个或多个文件的校验和，用于完整性验证与变更确认。

- 默认算法：`sha256`
- 输出统一包含 `path`, `algo`, `digest`

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path... | yes | 要计算的文件路径 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--algo` | Enum(sha256,sha1,md5) | sha256 | 摘要算法 |
| | `--limit` | Int | 无 | 最多返回 N 条结果 |

## Output

### Text
```text
sha256  src/main.rs  3d8c6f3a0e9d...
```

### JSON
```json
{
  "items": [
    {
      "path": "src/main.rs",
      "algo": "sha256",
      "digest": "3d8c6f3a0e9d..."
    }
  ],
  "truncated": false
}
```

### XML
```xml
<result>
  <items truncated="false">
    <item path="src/main.rs" algo="sha256" digest="3d8c6f3a0e9d..."/>
  </items>
</result>
```

## Examples

```bash
checksum src/main.rs
checksum src/main.rs Cargo.toml --json
checksum --algo sha1 src/main.rs
```

## Implementation Notes

- Phase 4 新增命令
- 推荐实现在 `src/builtins/fs.rs`
- 仅支持文件输入；目录输入返回错误
