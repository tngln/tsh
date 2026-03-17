# `write` — 创建或覆盖文件

## Synopsis

```
write <path:Path> [content:String]
```

## Description

创建新文件或覆盖已有文件的全部内容。自动创建不存在的父目录。

- 默认覆盖模式：文件已存在时替换全部内容
- `-a`/`--append` 模式：追加到文件末尾
- `--stdin` 模式：从管道读取内容
- heredoc 模式：`write <path> <<EOF ... EOF`
- 内容为空且无 `--stdin` 时创建空文件
- 文本内容仅支持 UTF-8；非 UTF-8 输入直接报错

输入互斥规则：
- inline `content` 与 `--stdin` 互斥
- inline `content` 与 heredoc 互斥

写入前自动保存文件旧版本到内存，支持 `undo` 回退。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path | yes | 目标文件路径 |
| `content` | String | no | 要写入的内容 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-a` | `--append` | Bool | false | 追加模式 |
| | `--stdin` | Bool | false | 从管道/stdin 读取内容 |

## Output

### Text
```
wrote src/helper.rs (3 lines, 45 bytes)
```

### JSON
```json
{"path": "src/helper.rs", "action": "write", "lines": 3, "bytes": 45}
```

### XML
```xml
<result>
  <file path="src/helper.rs" action="write" lines="3" bytes="45"/>
</result>
```

## Examples

```bash
write src/helper.rs "fn help() {}\n"
write README.md "# My Project"
echo "appended line" | write -a log.txt --stdin
write src/main.rs <<EOF
fn main() {
  println!("hello");
}
EOF
write src/empty.rs
```

## Implementation Notes

- Phase 2.1 新增命令
- 实现在 `src/builtins/edit.rs`
- 自动创建父目录（等价于 `mkdir -p`）
- 写入前备份旧内容到 undo 栈
- 路径验证通过 `CapabilityPolicy`（必须在 writable 路径内）
- 非 UTF-8 输入返回 `InvalidEncoding` 错误
