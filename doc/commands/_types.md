# tsh 统一类型系统参考

所有命令签名中的参数和 flag 均使用以下类型。解析器在命令执行前完成类型校验，命令实现不需要手写类型转换。

## ArgType 枚举

| Type | Rust 类型 | 描述 | 示例值 |
|---|---|---|---|
| `String` | `String` | 任意文本 | `"hello"`, `foo` |
| `Int` | `i64` | 整数 | `42`, `-1`, `0` |
| `Bool` | `bool` | 布尔值（flag 默认 false，出现即 true） | `true`, `false` |
| `Path` | `PathBuf` | 工作区相对路径，自动验证边界 | `src/main.rs`, `.` |
| `Glob` | `String` | glob 模式，Shell 层展开 | `*.rs`, `src/**/*.rs` |
| `Regex` | `String` | 正则表达式，验证语法合法性 | `fn\s+\w+` |
| `Enum(variants)` | `String` | 枚举值，限定在 variants 中选择 | `f`, `d`（`--type f\|d`） |
| `Duration` | `Duration` | 时间长度，支持后缀 `s/m/h` | `30s`, `5m`, `1h` |
| `Size` | `u64` | 字节大小，支持后缀 `K/M/G` | `100M`, `1G`, `512K` |
| `Ref` | `String` | VCS 引用，如 `@`, `@~1`, `#3`, hash 前缀 | `@`, `@~2`, `abc123` |

## 签名标注约定

在命令文档中，参数使用 `<name:Type>` 表示必选，`[name:Type]` 表示可选：

```
replace <path:Path> <start:Int> <end:Int> <content:String>
find [path:Path] [flags]
run <program:String> [args:String...] --timeout <dur:Duration>
```

- `...` 后缀表示可变参数（0 到多个）
- Flag 类型为 `Bool` 时无需值，出现即为 `true`
- Flag 类型为其他时，需要值：`--timeout 30s`

## 全局 Flag

以下 flag 对所有命令生效，解析器自动剥离，不在各命令签名中重复列出：

| Flag | Type | 描述 |
|---|---|---|
| `--json` | `Bool` | 输出 JSON 格式 |
| `--xml` | `Bool` | 输出 XML 格式 |

互斥：`--json` 与 `--xml` 不可同时使用。均未指定时输出文本格式。

也可通过环境变量 `TSH_OUTPUT=json|xml|text` 全局设置，命令行 flag 优先。

## 类型错误格式

当参数类型不匹配时，统一错误格式：

```
error: invalid value for <param_name>
  expected: <expected_type>
  got:      <actual_value>
  hint:     <fix_suggestion>
```

示例：
```
error: invalid value for <start>
  expected: Int
  got:      "abc"
  hint:     provide an integer line number, e.g. 10
```
