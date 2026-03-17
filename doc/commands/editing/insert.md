# `insert` — 在指定行前插入内容

## Synopsis

```
insert <path:Path> <line:Int> [content:String] [flags]
```

## Description

在文件的指定行号之前插入内容。

- `line=0`：在文件开头插入
- `line > 文件行数`：在文件末尾追加
- 插入前自动备份旧内容到 undo 栈
- 支持 `--stdin` 和 heredoc 输入内容
- 文本内容仅支持 UTF-8；非 UTF-8 输入直接报错

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path | yes | 目标文件路径 |
| `line` | Int | yes | 在此行之前插入（1-indexed）。0 = 开头，> EOF = 末尾 |
| `content` | String | no | 要插入的内容（可改用 `--stdin` 或 heredoc） |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--stdin` | Bool | false | 从管道/stdin 读取插入内容 |

## Output

### Text
```
inserted at src/main.rs line 5 (2 lines inserted, 47 total)
```

### JSON
```json
{"path": "src/main.rs", "action": "insert", "line": 5, "lines_inserted": 2, "total_lines": 47}
```

### XML
```xml
<result>
  <edit path="src/main.rs" action="insert" line="5" lines_inserted="2" total_lines="47"/>
</result>
```

## Examples

```bash
insert src/main.rs 1 "// Copyright 2026\n"
insert src/lib.rs 0 "// file header\n"
insert src/main.rs 999 "// appended at end\n"
echo "// inserted from stdin" | insert src/main.rs 5 --stdin
insert src/main.rs 5 <<EOF
// inserted from heredoc
let x = 1;
EOF
```

## Implementation Notes

- Phase 2.1 新增命令
- 实现在 `src/builtins/edit.rs`
- 备份至 undo 栈
- 路径验证通过 `CapabilityPolicy`
- `content` / `--stdin` / heredoc 三种输入方式互斥解析
- 非 UTF-8 输入返回 `InvalidEncoding` 错误
