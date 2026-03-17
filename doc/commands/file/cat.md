# `cat` — 输出文件全部内容

## Synopsis

```
cat <path:Path...>
```

## Description

将一个或多个文件的全部内容输出到 stdout。多个文件时按顺序拼接。

与 `read` 的区别：`cat` 输出全文且不带行号，`read` 支持行范围且默认带行号。`cat` 适合短文件或需要完整内容的场景。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path... | yes | 一个或多个文件路径 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-n` | `--number` | Bool | false | 显示行号 |

## Output

### Text
```
fn main() {
    println!("Hello, world!");
}
```

### JSON
```json
{"path": "src/main.rs", "content": "fn main() {\n    println!(\"Hello, world!\");\n}\n", "lines": 3}
```

### XML
```xml
<result>
  <file path="src/main.rs" lines="3">
    <content>fn main() {
    println!("Hello, world!");
}</content>
  </file>
</result>
```

## Examples

```bash
cat src/main.rs
cat -n src/main.rs
cat README.md Cargo.toml
```

## Implementation Notes

- 现有实现在 `src/builtins.rs`，迁移至 `src/builtins/text.rs`
- 路径验证通过 `CapabilityPolicy`
