# `mkdir` — 创建目录

## Synopsis

```
mkdir <path:Path...>
```

## Description

创建一个或多个目录。默认行为等价于 `mkdir -p`（自动创建所有不存在的父目录）。目录已存在时静默成功。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path... | yes | 一个或多个目录路径 |

## Flags

无（仅全局 `--json`/`--xml`）。

## Output

### Text
```
created src/builtins/
created tests/integration/
```

### JSON
```json
{"created": ["src/builtins", "tests/integration"]}
```

### XML
```xml
<result>
  <created>
    <path>src/builtins</path>
    <path>tests/integration</path>
  </created>
</result>
```

## Examples

```bash
mkdir src/builtins
mkdir src/new tests/e2e docs/api
```

## Implementation Notes

- Phase 4 新增命令
- 实现在 `src/builtins/fs.rs`
- 始终等价于 `-p` 模式（AI 不需要判断父目录是否存在）
- 路径验证通过 `CapabilityPolicy`
