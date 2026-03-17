# `tree` — 显示目录树

## Synopsis

```
tree [path:Path] [flags]
```

## Description

以树形结构显示目录内容。默认最大深度 3 层。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `path` | Path | no | 目标目录，默认当前目录 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-L` | `--depth` | Int | 3 | 最大深度 |
| `-I` | `--ignore` | Glob | | 忽略匹配的文件/目录 |
| `-d` | `--dirs-only` | Bool | false | 只显示目录 |
| `-s` | `--size` | Bool | false | 显示文件大小 |

## Output

### Text
```
.
├── Cargo.toml
├── README.md
├── src/
│   ├── main.rs
│   ├── shell.rs
│   ├── parser.rs
│   ├── builtins.rs
│   └── capability.rs
└── doc/
    └── plan.md
```

### JSON
```json
{
  "name": ".",
  "type": "dir",
  "children": [
    {"name": "Cargo.toml", "type": "file", "size": 245},
    {"name": "src", "type": "dir", "children": [
      {"name": "main.rs", "type": "file", "size": 120},
      {"name": "shell.rs", "type": "file", "size": 1200}
    ]},
    {"name": "doc", "type": "dir", "children": [
      {"name": "plan.md", "type": "file", "size": 15000}
    ]}
  ]
}
```

### XML
```xml
<result>
  <dir name=".">
    <file name="Cargo.toml" size="245"/>
    <dir name="src">
      <file name="main.rs" size="120"/>
      <file name="shell.rs" size="1200"/>
    </dir>
    <dir name="doc">
      <file name="plan.md" size="15000"/>
    </dir>
  </dir>
</result>
```

## Examples

```bash
tree
tree src/ -L 2
tree --dirs-only
tree -s --ignore "target"
tree --json
```

## Implementation Notes

- Phase 3.3 新增命令
- 实现在 `src/builtins/nav.rs`
- 遵守 `.gitignore`（同 find）
- JSON 输出为嵌套树结构
