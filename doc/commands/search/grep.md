# `grep` — 搜索文件内容（ripgrep-native）

别名：`rg`

## Synopsis

```
grep <pattern:Regex> [path:Path...] [flags]
```

## Description

在文件中搜索匹配 pattern 的行。底层使用 ripgrep Rust crate 实现，兼容 ripgrep 高频参数与语义。

默认行为：
- 递归搜索当前目录
- 跳过二进制文件
- 遵守 `.gitignore`/`.ignore`/`.rgignore`
- 行号默认开启（AI-friendly）

`grep` 和 `rg` 是同一命令的两个入口，完全等价。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `pattern` | Regex | yes | 搜索模式（默认正则，`-F` 切换为字面） |
| `path` | Path... | no | 搜索路径，默认当前目录 |

## Flags

### 模式控制

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-e` | `--regexp` | Regex | | 额外 pattern，可重复 |
| `-f` | `--file` | Path | | 从文件读取 pattern（每行一个） |
| `-F` | `--fixed` | Bool | false | 字面匹配（非正则） |
| `-P` | `--pcre2` | Bool | false | 启用 PCRE2 引擎 |
| | `--engine` | Enum(default,pcre2,auto) | default | 选择正则引擎 |

### 大小写

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-i` | `--ignore-case` | Bool | false | 大小写不敏感 |
| `-s` | `--case-sensitive` | Bool | true | 大小写敏感（显式） |
| `-S` | `--smart-case` | Bool | false | 智能大小写 |

### 匹配范围

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-w` | `--word` | Bool | false | 全词匹配 |
| `-x` | `--line-regexp` | Bool | false | 整行匹配 |
| `-o` | `--only-matching` | Bool | false | 仅输出匹配片段 |

### 上下文

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-C` | `--context` | Int | 0 | 上下文行数 |
| `-A` | `--after` | Int | 0 | 匹配后 N 行 |
| `-B` | `--before` | Int | 0 | 匹配前 N 行 |

### 输出控制

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-l` | `--files-only` | Bool | false | 只输出文件名 |
| | `--files-without-match` | Bool | false | 只输出不匹配的文件 |
| `-c` | `--count` | Bool | false | 每文件匹配数 |
| `-n` | `--line-number` | Bool | **true** | 显示行号 |
| | `--column` | Bool | false | 显示列号 |
| | `--sort` | Enum(none,path,modified,created,accessed) | none | 排序输出 |
| | `--sortr` | Enum(none,path,modified,created,accessed) | none | 逆序排序 |

### 文件过滤

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-g` | `--glob` | Glob | | include/exclude glob（`!` 前缀排除） |
| `-t` | `--type` | String | | 按文件类型搜索，可重复 |
| `-T` | `--type-not` | String | | 排除文件类型，可重复 |
| | `--type-list` | Bool | false | 输出支持的文件类型 |
| | `--include` | Glob | | 只搜索匹配 glob 的文件 |
| | `--exclude` | Glob | | 排除匹配 glob 的文件 |
| | `--max-count` | Int | | 每文件最大匹配数 |
| | `--max-depth` | Int | | 最大搜索深度 |
| | `--max-filesize` | Size | | 跳过超大文件 |

### 高级

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| `-u/-uu/-uuu` | `--unrestricted` | Bool | false | 逐级关闭智能过滤 |
| `-.` | `--hidden` | Bool | false | 搜索隐藏文件 |
| `-L` | `--follow` | Bool | false | 跟随软链接 |

### 安全限制

tsh 中禁用以下 ripgrep 选项（安全策略优先）：
- `--pre`（会拉起任意外部进程）
- `--search-zip`（同上）
- `--replace`（延后考虑）

## Output

### Text
```
src/main.rs:5:fn main() {
src/main.rs:12:    shell.run();
src/parser.rs:8:fn parse(input: &str) {
```

### JSON
```json
[
  {"path": "src/main.rs", "line": 5, "content": "fn main() {", "before": [], "after": []},
  {"path": "src/main.rs", "line": 12, "content": "    shell.run();", "before": [], "after": []}
]
```

`--json` 对齐 ripgrep JSON Lines 消息模型（begin/match/context/end/summary）。

### XML
```xml
<result>
  <match>
    <path>src/main.rs</path>
    <line>5</line>
    <content>fn main() {</content>
  </match>
  <match>
    <path>src/main.rs</path>
    <line>12</line>
    <content>    shell.run();</content>
  </match>
</result>
```

`--xml` 采用与 JSON 等价的消息类型：`<begin>`, `<match>`, `<context>`, `<end>`, `<summary>`。

## 退出码

- `0`: 有匹配
- `1`: 无匹配
- `2`: 发生错误

## Examples

```bash
grep "fn main" src/
grep -i "todo" --type rust
grep -F "exact string" src/main.rs
grep "pattern" -C 3 --json
rg "fn\s+\w+" --type rust --sort path
grep --type-list
```

## Implementation Notes

- Phase 3.1 / Phase 9 定义
- 实现在 `src/builtins/search.rs`
- 底层使用 `grep`, `grep-searcher`, `grep-printer`, `ignore`, `globset` crate
- `grep` 与 `rg` 在命令注册表中注册为同一 `Command` 实现的两个别名
- 搜索前通过 `CapabilityPolicy` 验证路径
- `help grep --compat rg` 输出与 ripgrep 的差异清单
