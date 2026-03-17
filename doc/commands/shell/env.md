# `env` — 管理环境变量

## Synopsis

```
env [name:String] [value:String]
```

## Description

查看和管理 session 内的环境变量。行为根据参数数量变化：

- 无参数：列出所有环境变量
- 1 个参数：查看指定变量的值
- 2 个参数（`NAME=value` 或 `NAME value`）：设置变量
- `-u NAME`：删除变量

环境变量仅在当前 session 内有效，不持久化。

内建特殊变量：
- `$?` — 上条命令的退出码

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `name` | String | no | 变量名 |
| `value` | String | no | 变量值（设置模式） |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-u` | `--unset` | String | | 删除指定变量 |

## Output

### Text（列出全部）
```
HOME=/home/user
TSH_OUTPUT=json
PATH=/usr/bin:/bin
```

### Text（查看单个）
```
json
```

### JSON（列出全部）
```json
{"variables": {"HOME": "/home/user", "TSH_OUTPUT": "json", "PATH": "/usr/bin:/bin"}}
```

### XML
```xml
<result>
  <variables>
    <var name="HOME">/home/user</var>
    <var name="TSH_OUTPUT">json</var>
  </variables>
</result>
```

## Examples

```bash
env
# 列出所有变量

env HOME
# /home/user

env TSH_OUTPUT json
# (设置 TSH_OUTPUT=json)

env TSH_OUTPUT=json
# (等价写法)

env -u TSH_OUTPUT
# (删除 TSH_OUTPUT)
```

## Implementation Notes

- Phase 5.5 定义
- 实现在 `src/builtins/info.rs`
- 变量存储在 `Shell` 结构体的 `HashMap<String, String>` 中
- `$VAR` / `${VAR}` 在 parser 层展开（Phase 5.5）
