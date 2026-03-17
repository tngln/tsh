# `help` — 显示命令帮助

## Synopsis

```
help [command:String]
```

## Description

显示命令帮助信息。无参数时显示所有可用命令的简要列表。给定命令名时显示该命令的完整签名、参数说明和示例。

特殊模式：
- `help --list` — 简洁命令列表（名称 + 一句话描述）
- `help --json` — 输出所有命令的完整 JSON schema，供 AI Agent 注册 tool definitions
- `help <command> --compat rg` — 显示 tsh 命令与外部工具的差异清单（用于 grep）

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `command` | String | no | 要查看帮助的命令名 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--list` | Bool | false | 简洁列表模式 |
| | `--compat` | String | | 显示与指定外部工具的差异 |

## Output

### Text（无参数）
```
Available commands:

  File:     ls, cat, read, write, head, tail, mkdir, touch, cp, mv, rm, wc
  Edit:     replace, insert, delete, patch, apply-edits, undo
  Search:   grep, find, tree, diff
  Shell:    pwd, cd, echo, env, which, inspect, help, exit
  VCS:      commit, log, status, show, revert, diff-commit
  Todo:     todo
  Process:  run, spawn, jobs, wait, kill, pipe, capture, parallel, retry, timeout

Type 'help <command>' for details.
```

### Text（指定命令）
```
replace <path:Path> <start:Int> <end:Int> <content:String>

  Replace lines start..end (inclusive, 1-indexed) with content.

  Flags:
    --dry-run    Show what would change without modifying the file

  Examples:
    replace src/main.rs 10 15 "new code here"
    replace src/lib.rs 1 1 "// updated header" --dry-run
```

### JSON
```json
{
  "commands": [
    {
      "name": "replace",
      "description": "Replace lines in a file",
      "positional": [
        {"name": "path", "type": "Path", "required": true},
        {"name": "start", "type": "Int", "required": true},
        {"name": "end", "type": "Int", "required": true},
        {"name": "content", "type": "String", "required": true}
      ],
      "flags": [
        {"long": "--dry-run", "type": "Bool", "default": false}
      ],
      "examples": ["replace src/main.rs 10 15 \"new code\""]
    }
  ]
}
```

### XML
```xml
<result>
  <commands>
    <command name="replace">
      <description>Replace lines in a file</description>
      <positional name="path" type="Path" required="true"/>
      <flags>
        <flag long="--dry-run" type="Bool" default="false"/>
      </flags>
    </command>
  </commands>
</result>
```

## Examples

```bash
help
help replace
help --list
help --json
help grep --compat rg
```

## Implementation Notes

- 现有实现在 `src/builtins.rs`，迁移至 `src/builtins/info.rs`
- 从全局命令注册表读取所有 `CommandSignature`，自动生成
- `--json` 模式输出的 schema 可直接作为 AI Agent 的 function-calling tool definitions
- Phase 6.4 增强：`--list` 和 `--compat` 模式
