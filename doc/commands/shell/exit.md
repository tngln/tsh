# `exit` — 退出 tsh

## Synopsis

```
exit [code:Int]
```

## Description

退出 tsh shell 进程。可选的退出码参数设置进程退出码，默认为 0。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `code` | Int | no | 退出码，默认 `0` |

## Flags

无。

## Output

无输出（进程直接退出）。

## Examples

```bash
exit
# 以退出码 0 退出

exit 1
# 以退出码 1 退出
```

## Implementation Notes

- 现有实现在 `src/builtins.rs`，迁移至 `src/builtins/info.rs`
- 设置 `Shell.running = false` 并记录退出码
