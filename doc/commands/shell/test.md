# `test` — 条件判断

## Synopsis

```text
test [expr]
```

## Description

提供最小条件原语，配合 `&&` 与 `||` 做命令级条件控制。

- `0` 表示 true
- `1` 表示 false
- `2` 表示执行错误（参数错误、路径不可访问等）

该命令不引入 shell 脚本语法，只提供固定子集。

## Supported Expressions

| Form | Description |
|---|---|
| `test -e <path:Path>` | 路径存在 |
| `test -f <path:Path>` | 是普通文件 |
| `test -d <path:Path>` | 是目录 |
| `test -s <path:Path>` | 文件非空 |
| `test -z <value:String>` | 字符串为空 |
| `test -n <value:String>` | 字符串非空 |
| `test <a:String> = <b:String>` | 字符串相等 |
| `test <a:String> != <b:String>` | 字符串不等 |

## Flags

无（仅全局 `--json`/`--xml`）。

## Output

文本模式默认无输出（仅使用退出码）。

### JSON
```json
{"result": true}
```

### XML
```xml
<result value="true"/>
```

## Examples

```bash
test -e Cargo.toml && run cargo check
test -d src/tests || mkdir src/tests
test -n "$TSH_OUTPUT" && echo "output mode is set"
```

## Implementation Notes

- Phase 5.9 新增命令
- 推荐实现在 `src/builtins/info.rs`
- 涉及路径判断时通过 `CapabilityPolicy` 验证
