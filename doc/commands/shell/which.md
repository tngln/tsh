# `which` — 查找命令位置

## Synopsis

```
which <command:String>
```

## Description

显示给定命令名对应的类型和位置：

- 内建命令：输出 `builtin`
- 策略允许的外部命令：输出其绝对路径
- 未找到或被策略禁止：报错

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `command` | String | yes | 要查找的命令名 |

## Flags

无（仅全局 `--json`/`--xml`）。

## Output

### Text
```
grep: builtin
```
或
```
cargo: /usr/bin/cargo (allowed by policy)
```

### JSON
```json
{"command": "cargo", "type": "external", "path": "/usr/bin/cargo", "allowed": true}
```

### XML
```xml
<result>
  <command name="cargo" type="external" path="/usr/bin/cargo" allowed="true"/>
</result>
```

## Examples

```bash
which grep
# grep: builtin

which cargo
# cargo: /usr/bin/cargo (allowed by policy)

which rm
# rm: builtin

which dangerous-tool
# error: command not found or denied by policy: dangerous-tool
```

## Implementation Notes

- 现有实现在 `src/builtins.rs`，迁移至 `src/builtins/info.rs`
- 先查内建命令注册表，再查策略文件允许列表和 `$PATH`
- Phase 6 后需检查 `.tsh-policy.toml` 的 `[external]` 节
