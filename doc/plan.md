# Plan: tsh — AI Coding Agent Shell

**TL;DR**: tsh 是一个 Rust 编写的受限 shell，为 AI Coding Agent 提供跨平台、沙箱化的命令行环境。借鉴 Nushell 的结构化输出和类型化命令签名，保留 UNIX 经验的命令名和 flag 约定，新增面向 AI 的行级编辑和 patch 能力。所有命令第一天就支持 `--json` 与 `--xml`。外部工具由 `.tsh-policy.toml` 策略文件管控。

---

### Design Principles

**From Nushell**
1. **结构化输出** — 所有命令支持 `--json` 与 `--xml`，输出可直接被 AI 解析为结构化数据
2. **类型化命令签名** — 每个命令声明参数类型，实现自动帮助和校验
3. **跨平台一致性** — Windows/macOS/Linux 行为完全一致
4. **富错误消息** — 带上下文的错误，指出问题位置并给出建议

**Maximizing UNIX Experience**
1. **熟悉的命令名** — ls, cat, grep, find, cp, mv, rm, mkdir 等
2. **标准 flag 约定** — -r(recursive), -n(line numbers), -i(ignore case)，同时支持长 flag
3. **管道模型** — `cmd1 | cmd2` stdout→stdin 链接
4. **标准引用** — 单引号(literal)，双引号(含转义)

**AI-Specific Defaults**
1. **行号默认显示** — grep、read 默认带行号
2. **工作区相对路径** — 所有输出使用相对路径
3. **无注入风险** — 无 eval、无命令替换 `$()`、无变量中的 glob 展开
4. **确定性输出** — 同一输入总是产生相同格式的输出
5. **UTF-8 Everywhere** — 所有文本命令默认且仅支持 UTF-8；非 UTF-8 输入直接报错并返回修复建议

---

### Phase 1: Structured Output & Command Framework

**目标**: 重构命令系统，引入 Nushell 风格的 `Command` trait 和结构化输出，为后续所有命令打基础。

**1.1 — Command trait 与 CommandSignature**

参照 Nushell 的 `Command` trait，每个命令声明签名：

```rust
trait Command {
    fn signature(&self) -> CommandSignature;
    fn run(&self, ctx: &mut CommandContext) -> CommandResult;
}
```

`CommandSignature` 包含: name, description, positional args (名称/类型/必选?), flags (短/长/类型/默认值), examples。

`CommandContext` 包含: cwd, policy 引用, parsed args, stdin 数据, output_mode (Text | Json | Xml)。

`CommandResult`: `Ok(Output)` | `Err(ShellError)`. `Output` 为 enum: `Text(String)` | `Table(Vec<BTreeMap>)` | `Lines(Vec<...>)` | `Nothing`。

**1.2 — 内建参数类型系统 (ArgType)**

借鉴 Nushell 的签名系统，tsh 内建统一参数类型，命令在解析阶段就做强类型校验：

```rust
enum ArgType {
    String,
    Int,
    Bool,
    Path,
    Glob,
    Regex,
    Enum(&'static [&'static str]),
    Duration,
    Size,
    Ref,
}
```

- `CommandSignature` 中每个 positional/flag 都声明 `ArgType`
- 解析器输出 `TypedValue`，命令实现无需手写字符串转型
- 自动生成 `help <command>` 参数说明与示例
- 统一错误: 参数名、期望类型、实际值、修复建议

示例：`replace <path:Path> <start:Int> <end:Int> <content:String>`。

**1.3 — OutputMode 与 `--json`/`--xml` 全局 flag**

- 全局 `--json`/`--xml` flag：解析时剥离，设置 `ctx.output_mode`
- 环境变量 `TSH_OUTPUT=json|xml|text` 可全局启用
- `Output::Table` → JSON array of objects; `Output::Text` → `{"text": "..."}`; `Output::Lines` → JSON array
- XML 输出使用稳定 schema，根节点统一为 `<result>`
- 文本模式下 `Output::Table` 渲染为对齐表格（列宽自适应）

XML 示例：
```xml
<result>
  <matches>
    <match>
      <path>src/main.rs</path>
      <line>5</line>
      <content>fn main() {</content>
    </match>
  </matches>
</result>
```

**1.4 — 迁移现有 10 个 builtin 到新 trait**

将 pwd, cd, ls, cat, read, echo, which, inspect, help, exit 全部迁移为 Command trait 实现。ls 输出改为 `Table` 类型（包含 name, type, size 列）。

**1.5 — Parser: 转义序列增强**

双引号内支持: `\n`→newline, `\t`→tab, `\\`→反斜杠, `\r`→CR, `\"`→引号。

---

### Phase 2: File Editing Primitives

**目标**: AI 最核心的能力 — 精准文件编辑。提供行级命令和 patch 两种模式。

**2.1 — 行级编辑命令**

| Command | Signature | Behavior |
|---|---|---|
| `write <path> [content]` | 1-2 args, `-a`/`--append`, `--stdin` | 创建/覆盖文件。自动创建父目录。`-a` 追加模式。`--stdin` 从管道读取内容 |
| `replace <path> <start> <end> <content>` | 4 args, `--dry-run` | 替换 start 到 end 行(1-indexed, inclusive)为 content |
| `insert <path> <line> <content>` | 3 args | 在 line 之前插入。line=0 在开头，line>EOF 在末尾 |
| `delete <path> <start> <end>` | 3 args, `--dry-run` | 删除 start 到 end 行 |

**内容输入模式（避免大段字符串转义）**

- `write`/`insert`/`replace` 支持三种输入：inline string、`--stdin`、heredoc (`<<EOF ... EOF`)
- 当使用 heredoc/`--stdin` 时，内容按原样写入，不做额外转义处理
- `--stdin` 与 inline content 互斥；同时提供时返回参数冲突错误
- 文本内容必须为 UTF-8；检测到非 UTF-8 输入时返回 `InvalidEncoding` 错误

所有编辑命令的 JSON 输出格式:
```json
{"path": "src/main.rs", "action": "replace", "lines_removed": 3, "lines_inserted": 2, "total_lines": 45}
```

所有编辑命令在执行前先保存文件的上一版本到内存，支持 `undo`。

**2.2 — Patch 模式**

| Command | Signature | Behavior |
|---|---|---|
| `patch <path>` | 1 arg, `--stdin`, `--dry-run`, `--fuzz N` | 从 stdin 读取 unified diff 并应用到文件 |
| `apply-edits <json_path>` | 1 arg, `--dry-run` | 批量应用 JSON 格式的编辑操作（全体成功或全体回滚） |

`apply-edits` 的 JSON 格式:
```json
{"edits": [
  {"path": "src/main.rs", "action": "replace", "start": 10, "end": 15, "content": "new code\n"},
  {"path": "src/lib.rs", "action": "insert", "line": 1, "content": "// header\n"},
  {"path": "src/old.rs", "action": "delete_file"}
]}
```

**2.3 — Undo**

| Command | Signature | Behavior |
|---|---|---|
| `undo <path>` | 1 arg | 撤销对该文件的最后一次编辑操作。每个文件保留一级 undo |

---

### Phase 3: Search & Code Navigation

**目标**: AI Agent 花大量时间搜索代码。提供 grep/find/outline/tree/diff，并尽量用最短、最无歧义的结构化结果替代整文件读取。

**3.1 — grep (ripgrep-native interface)**

```
grep <pattern> [path...] [flags]
```

兼容别名：`rg <pattern> [path...] [flags]`（与 ripgrep 心智模型一致）。

设计原则：默认保持 AI 友好（结构化、确定性、安全），同时兼容 ripgrep 高频参数与语义。

| Flag | Long | Default | Description |
|---|---|---|---|
| `-e PATTERN` | `--regexp PATTERN` | | 额外 pattern，可重复 |
| `-f FILE` | `--file FILE` | | 从文件读取 pattern（每行一个） |
| `-i` | `--ignore-case` | off | 大小写不敏感 |
| `-s` | `--case-sensitive` | on | 大小写敏感（显式开启） |
| `-S` | `--smart-case` | off | 智能大小写 |
| `-w` | `--word` | off | 全词匹配 |
| `-x` | `--line-regexp` | off | 整行匹配 |
| `-l` | `--files-only` | off | 只输出文件名 |
| `--files-without-match` | | off | 只输出不匹配文件 |
| `-c` | `--count` | off | 输出每文件匹配数 |
| `-C N` | `--context N` | 0 | 上下文行数 |
| `-A N` | `--after N` | 0 | 匹配后 N 行 |
| `-B N` | `--before N` | 0 | 匹配前 N 行 |
| `-F` | `--fixed` | off | 字面匹配（非正则） |
| `-P` | `--pcre2` | off | 启用 PCRE2 引擎（可选） |
| `--engine` | `<default|pcre2|auto>` | default | 选择正则引擎 |
| `-g GLOB` | `--glob GLOB` | | include/exclude glob（支持 `!`） |
| `-t TYPE` | `--type TYPE` | | 按文件类型搜索，可重复 |
| `-T TYPE` | `--type-not TYPE` | | 排除文件类型，可重复 |
| `--type-list` | | off | 输出支持的文件类型 |
| `-u/-uu/-uuu` | `--unrestricted` | off | 逐级关闭智能过滤 |
| `-.` | `--hidden` | off | 搜索隐藏文件 |
| `-L` | `--follow` | off | 跟随软链接 |
| `-n` | `--line-number` | **on** | 显示行号（AI 默认开启） |
| `--column` | | off | 显示列号 |
| `-o` | `--only-matching` | off | 仅输出匹配片段 |
| `--sort` | `<none|path|modified|created|accessed>` | none | 排序输出 |
| `--sortr` | `<none|path|modified|created|accessed>` | none | 逆序排序 |
| | `--include <glob>` | | 只搜索匹配 glob 的文件 |
| | `--exclude <glob>` | | 排除匹配 glob 的文件 |
| | `--max-count N` | | 每文件最大匹配数 |
| | `--max-depth N` | | 最大搜索深度 |
| | `--max-filesize <N[K|M|G]>` | | 跳过超大文件 |
| | `--json` | off | JSON Lines 输出（rg 兼容） |
| | `--xml` | off | XML Lines 输出（tsh 扩展） |

默认行为: 递归搜索、跳过二进制文件、遵守 .gitignore/.ignore/.rgignore。

兼容说明：
- 与 rg 一致支持 `PATTERN [PATH...]`、`-e`、`-f`、`--` 分隔符。
- `grep --json` 对齐 ripgrep JSON Lines 消息模型（begin/match/context/end/summary）。
- 新增 `--xml`，采用与 JSON 等价的消息类型：`<begin>`, `<match>`, `<context>`, `<end>`, `<summary>`。
- 在 tsh 中禁用 `--pre`、`--search-zip` 等会拉起任意外部进程的能力（安全策略优先）。

文本输出: `<path>:<line>:<content>`

JSON 输出:
```json
[{"path": "src/main.rs", "line": 5, "content": "fn main() {", "before": [], "after": []}]
```

XML 输出:
```xml
<result>
  <match>
    <path>src/main.rs</path>
    <line>5</line>
    <content>fn main() {</content>
  </match>
</result>
```

**3.2 — find**

```
find [path] [flags]
```

| Flag | Long | Default | Description |
|---|---|---|---|
| `-name` | `--name <glob>` | | 文件名 glob 匹配 |
| `-type` | `--type f|d` | | 过滤文件/目录 |
| `-ext` | `--ext <ext>` | | 按扩展名过滤 |
| `-L N` | `--max-depth N` | 无限 | 最大深度 |
| | `--size +N|-N` | | 大小过滤（K/M/G 后缀） |

默认: 遵守 .gitignore，工作区相对路径输出。

**3.3 — outline**

```
outline <path> [flags]
```

按文件输出 top-level 符号概要，作为 `read` 之前的低上下文入口。默认只显示顶层定义；支持后续与 AST 能力对接。

| Flag | Long | Default | Description |
|---|---|---|---|
| | `--lang <auto|rust|ts|js|go>` | auto | 指定语言；默认按扩展名推断 |
| | `--include-nested` | off | 包含嵌套定义 |
| | `--kinds <csv>` | | 仅显示指定 kind（function,class,struct,enum,method,const,type 等） |

文本输出:
```text
src/parser.rs
  8   function  parse
  42  method    parse_expr      parent=Parser
  88  struct    Parser
```

JSON 输出:
```json
{"path":"src/parser.rs","symbols":[{"line":8,"kind":"function","name":"parse"},{"line":42,"kind":"method","name":"parse_expr","parent":"Parser"}]}
```

**3.4 — tree**

```
tree [path] [flags]
```

| Flag | Long | Default | Description |
|---|---|---|---|
| `-L N` | `--depth N` | 3 | 最大深度 |
| `-I` | `--ignore <glob>` | | 忽略匹配的文件/目录 |
| `-d` | `--dirs-only` | off | 只显示目录 |
| `-s` | `--size` | off | 显示文件大小 |

JSON 输出为嵌套树结构: `{"name": "src", "type": "dir", "children": [...]}`

**3.5 — diff**

```
diff <file1> <file2> [flags]
```

| Flag | Long | Default | Description |
|---|---|---|---|
| `-u N` | `--unified N` | 3 | unified diff 上下文行数 |
| | `--stat` | off | 只显示文件级统计 |
| | `--line-numbers` | on | 输出中显示行号 |

JSON 输出: `{"hunks": [{"old_start": 10, "new_start": 10, "old_lines": 3, "new_lines": 2, "changes": [...]}]}`

---

### Phase 4: File Management

**目标**: 完整的文件操作能力。

| Command | Signature | Key Behavior |
|---|---|---|
| `mkdir <path...>` | 1+ args | 默认 `-p`（创建父目录） |
| `touch <path>` | 1 arg | 创建空文件，自动建父目录 |
| `cp <src> <dst>` | 2 args, `-r`, `--dry-run` | 复制文件/目录。目录需 `-r` |
| `mv <src> <dst>` | 2 args, `--dry-run` | 移动/重命名 |
| `rm <path>` | 1 arg, `-r`, `-f`, `--dry-run` | 删除。目录需 `-r`。始终打印删除内容 |
| `head <path>` | 1 arg, `-n N`(default 20) | 显示前 N 行，带行号 |
| `tail <path>` | 1 arg, `-n N`(default 20) | 显示后 N 行，带行号 |
| `wc <path...>` | 1+ args, `-l`, `-w`, `-c` | 行数/词数/字节数 |
| `stat <path...>` | 1+ args | 显示文件元数据（type,size,modified,readonly） |
| `checksum <path...>` | 1+ args, `--algo` | 输出文件校验和（默认 sha256） |
| `path <subcommand> ...` | 子命令 | 路径拆解与规范化（basename/dirname/ext/stem/normalize/join） |

所有路径操作在执行前通过 `CapabilityPolicy` 验证工作区边界。

---

### Phase 5: Shell Composability

**目标**: 管道、重定向、链接 — 让命令可组合。

**5.1 — 管道 (Pipes)**

```bash
grep "TODO" src/ | wc -l
find . -ext rs | grep "test"
```

- 前一命令的 `Output` 序列化为文本传递给下一命令的 `ctx.stdin`
- 只有 builtin 参与管道（外部命令不支持，避免安全风险）

**5.2 — 输出重定向**

```bash
ls --json > files.json
grep "error" log.txt >> errors.txt
```

- `>` 截断写入, `>>` 追加
- 路径验证通过 CapabilityPolicy

**5.3 — 命令链接**

```bash
mkdir src/new && touch src/new/mod.rs
cargo build || echo "build failed"
grep "TODO" src/; echo "done"
```

- `&&` 前一命令成功则继续
- `||` 前一命令失败则继续
- `;` 无条件继续

**5.4 — Glob 展开**

```bash
cat src/*.rs
grep "fn" **/*.rs
```

- Shell 层展开 glob，传递匹配的路径列表给命令
- 只展开为工作区内路径
- 支持: `*`, `**`, `?`, `[abc]`, `{a,b}`

**5.5 — 环境变量**

```bash
$VAR, ${VAR}   — 在非引号和双引号中展开
$?             — 上条命令的 exit code
env            — 列出所有变量
env VAR        — 查看变量
env VAR=value  — 设置（仅 session 内有效）
env -u VAR     — 删除变量
```

**5.6 — 注释**

```bash
# this is a comment
grep "fn" src/  # inline comment
```

**5.7 — history**

```bash
history
history 20
history --grep "cargo"
history --json
```

- 显示当前 session 的命令历史，默认从旧到新并附带序号
- 支持 `history <n>` 仅显示最近 N 条
- 支持 `--grep <pattern>` 过滤历史项
- 支持 `--clear` 清空当前 session 历史
- 默认只记录用户输入的顶层命令；不展开内部重试、隐式子操作

推荐输出字段：`id`, `command`, `timestamp`, `exit_code`, `duration_ms`。

文本输出示例:
```text
1   pwd                              exit=0   2ms
2   grep "TODO" src/                exit=0   8ms
3   run cargo check                  exit=101 1240ms
```

JSON 输出示例:
```json
{"items":[{"id":1,"command":"pwd","exit_code":0,"duration_ms":2},{"id":2,"command":"grep \"TODO\" src/","exit_code":0,"duration_ms":8}]}
```

设计边界：
- `history` 是交互辅助，不替代 Phase 6 的审计日志
- 审计日志面向可追溯性；`history` 面向快速复盘与重复执行
- 后续可扩展 `!<id>` 或 `history --rerun <id>`，但不进入首发范围，避免增加 shell 歧义

**5.8 — Text Processing Primitives（sort / uniq / where）**

```bash
grep "TODO" src/ | sort | uniq
ps-log --json | where --field status --eq fail
```

| Command | Signature | Behavior |
|---|---|---|
| `sort [path]` | `-r` `-n` `-k N` `-u` | 排序行流；支持数值排序、字段排序、去重 |
| `uniq [path]` | `-c` `-d` `-i` | 去除相邻重复行，支持计数和仅重复输出 |
| `where` | `--contains` `--regex` `--field` `--eq` `--ne` | 管道过滤器，支持文本行和结构化行筛选 |

`where` 设计边界：不引入通用表达式语言，仅提供固定谓词组合，避免 shell 复杂化。

**5.9 — test 条件原语（配合 && / ||）**

```bash
test -e Cargo.toml && run cargo check
test -d src/tests || mkdir src/tests
```

支持子集：`-e`, `-f`, `-d`, `-s`, `-z`, `-n`, `<a> = <b>`, `<a> != <b>`。

- 退出码：`0` 为 true，`1` 为 false，`2` 为执行错误
- 文本模式默认无输出；`--json`/`--xml` 输出 `{ "result": true/false }`

**5.10 — Stdin 消费契约（确定性）**

- `write --stdin` / `insert --stdin` / `replace --stdin`: stdin 全量作为写入内容
- `grep`/`where`/`sort`/`uniq`/`wc`: 无 path 参数时消费 stdin
- `head`/`tail`: 有 path 时读取文件；无 path 时消费 stdin
- `find`/`tree`/`stat`/`path`: 不消费 stdin（提供 stdin 时返回“unused stdin”警告）

**5.11 — 输出截断与上下文预算**

- 列表类命令统一支持 `--limit N`（如 `grep`, `find`, `log`, `problems list`, `history`, `ps-log`）
- 达到限制时返回 `truncated=true` 元信息（文本/JSON/XML 一致语义）
- 与策略上限配合：命令级 `--limit` 用于主动控上下文，策略上限用于兜底安全

---

### Phase 6: Policy-Driven Governance & Integration

**目标**: 通过策略文件管控所有外部工具访问和文件权限。

**6.1 — `.tsh-policy.toml` 策略文件**

```toml
[external]
allow = ["git", "cargo", "rustc", "npm"]

[external.git]
allow = ["status", "log", "diff", "show", "branch", "add", "commit"]
deny = ["push --force", "reset --hard", "clean -fd"]

[external.cargo]
allow = ["build", "check", "test", "clippy", "fmt", "run"]

[paths]
writable = ["src/", "tests/", "docs/", "Cargo.toml"]
read_only = ["Cargo.lock", ".github/"]
deny = [".env", "secrets/", ".tsh-policy.toml"]

[limits]
max_file_size = "10MB"
max_output_lines = 10000
max_output_bytes = "4MB"
```

- Supersedes `TSH_ALLOW_EXTERNAL` 环境变量（但环境变量仍作为 fallback）
- 子命令级控制: `git status` 允许但 `git push --force` 禁止
- 路径权限: writable/read_only/deny 三层控制
- 资源限制: 防止 AI 创建超大文件或产生过多输出

**6.5 — 文本编码策略（UTF-8 Everywhere）**

- 所有文本命令仅接受 UTF-8 输入并输出 UTF-8
- 读取非 UTF-8 文件时返回 `InvalidEncoding`（包含 path 与 offset）
- 不提供编码转换能力；字符集处理留给用户在 shell 外部完成

**6.2 — 审计日志**

```bash
TSH_AUDIT_LOG=.tsh-audit.jsonl
```

每行一条 JSON:
```json
{"ts": "2026-03-17T10:30:00Z", "cmd": "replace", "args": ["src/main.rs", "10", "15", "..."], "exit": 0, "ms": 5}
```

**6.3 — 非交互模式**

虽然 REPL 是主模式，仍提供:
- `tsh -c "command"` — 单命令执行
- `tsh --batch script.tsh` — 批量执行
- `tsh --stdin` — 从管道读取命令

**6.4 — help 系统增强**

- `help <command>` — 显示签名、参数、示例
- `help --json` — 输出所有命令的完整 JSON schema（供 AI Agent 注册 tool definitions）
- `help --list` — 简洁命令列表

---

### Phase 12: Diagnostics & Problem Flow

**目标**: 为 AI 编程提供统一的问题入口。外部工具仍通过 `run`/`spawn` 执行，但其产出的编译错误、lint 警告、测试失败需要被压缩成稳定、可过滤、低上下文的结构化问题流。

**设计原则**
- **问题优先，不是日志优先** — 默认返回 actionable problems，而不是原始长日志
- **工具无关统一模型** — rustc、clippy、cargo test、tsc、eslint 等都收敛到同一个问题 schema
- **与执行解耦** — `run` 负责执行；`problems` 负责浏览、过滤、消费结果
- **保留原始出处** — 每条问题保留 tool/source/span/snippet，必要时可回溯到原日志

**12.1 — 问题命令**

| Command | Signature | Behavior |
|---|---|---|
| `problems` | 0 args, `--json`, `--xml` | 显示当前问题摘要（按 severity/tool 聚合） |
| `problems list` | `--path <glob>` `--tool <name>` `--severity <error|warning|info>` `--limit N` | 列出问题 |
| `problems show <id>` | 1 arg | 显示单条问题详情与上下文 |
| `problems clear` | `--tool <name>` | 清空缓存的问题视图（不删审计日志） |

问题统一字段：`id`, `tool`, `severity`, `message`, `path`, `line`, `column`, `code`, `snippet`, `hint`, `source_run_id`。

**12.2 — 自动接入外部执行**

- `run` / `wait` / `parallel` 完成后，若输出匹配已知工具格式，则自动提取 problems
- 首发优先支持：`rustc`, `cargo check`, `cargo clippy`, `cargo test`
- 其他工具逐步扩展为 parser 插件或适配器

**12.3 — 输出示例**

文本摘要:
```text
problems: 3 errors, 2 warnings
  rustc: 2 errors
  clippy: 1 error, 2 warnings
```

文本列表:
```text
#12  error    src/parser.rs:42:17   expected `;`
#13  warning  src/main.rs:8:5       unused import: `Shell`
```

JSON:
```json
{"items":[{"id":12,"tool":"rustc","severity":"error","path":"src/parser.rs","line":42,"column":17,"message":"expected `;`"}]}
```

**12.4 — 最小闭环位置**

- `outline` / `ast outline` 负责低成本看结构
- `read` / `grep` / `ast find` 负责定位
- `replace` / `patch` 负责修改
- `run` / `parallel` 负责执行检查
- `problems` 负责消费结果

后续一旦 `ast find` / `ast list` / `ast outline` 稳定，可在语义层继续扩展 `ast patch`，把“结构定位 + 文本编辑”压缩为单步操作；这部分不进入当前主线，单独记录在 `doc/plan_semantic.md`。

这套闭环比继续扩张 shell 语法更重要。

---

### Target Architecture

```
src/
  main.rs              — 入口, CLI 参数解析
  shell.rs             — REPL 循环, Command dispatch
  parser.rs            — Tokenizer, 管道/重定向/链接/glob/变量
  capability.rs        — 工作区沙箱, 路径验证
  policy.rs            — .tsh-policy.toml 解析与执行
  pipeline.rs          — 管道/重定向/链接执行引擎
  glob.rs              — 工作区内 glob 展开
  history.rs           — session 命令历史存储与查询
  output.rs            — Text/JSON 输出格式化, 表格渲染
  audit.rs             — 审计日志
  diagnostics.rs       — 问题提取、统一 schema、缓存视图
  vcs.rs               — 内建版本控制核心（快照、比较、存储）
  process.rs           — 外部进程启动、超时、信号、输出捕获
  job_manager.rs       — 后台进程注册、查询、生命周期管理
  builtins/
    mod.rs             — Command trait, CommandSignature, 注册表
    fs.rs              — ls, mkdir, touch, cp, mv, rm, head, tail, wc, stat, checksum, path
    edit.rs            — write, replace, insert, delete, undo, patch, apply-edits
    search.rs          — grep, find, outline
    nav.rs             — cd, pwd, tree
    text.rs            — echo, cat, read, diff, sort, uniq, where
    info.rs            — which, inspect, help, env, history, exit, test
    vcs.rs             — commit, log, status, show, revert, diff-commit
    process.rs         — run, spawn, jobs, wait, kill, capture, timeout, sleep
    proc_compose.rs    — pipe, parallel, retry
    proc_info.rs       — proc-policy, ps-log
    diagnostics.rs     — problems, problems list, problems show, problems clear
```

---

### Implementation Order & Dependencies

```mermaid
graph TD
    P1[Phase 1: Framework] --> P2[Phase 2: Editing]
    P1 --> P3[Phase 3: Search]
    P1 --> P4[Phase 4: File Mgmt]
    P2 --> P5[Phase 5: Composability]
    P3 --> P5
    P4 --> P5
    P5 --> P6[Phase 6: Governance]
    P1 --> P7[Phase 7: Built-in VCS]
    P3 --> P7
    P1 --> P10[Phase 10: Todo Manager]
    P2 --> P10
    P5 --> P11[Phase 11: Process Toolkit]
    P6 --> P11
    P3 --> P12[Phase 12: Diagnostics]
    P11 --> P12
```

### Decisions & Constraints

- **REPL 为主模式**，同时提供 `-c` 和 `--batch` 非交互模式
- **行级编辑 + patch 双模式** — 行级命令适合精确修改，patch 适合大段替换
- **外部工具完全由策略文件决定** — .tsh-policy.toml 控制 allow/deny
- **所有命令第一天支持 `--json` 与 `--xml`** — Nushell 风格，AI Agent 可直接 parse
- **UTF-8 Everywhere** — tsh 不做编码猜测和转码；非 UTF-8 文本直接报错
- **不实现**: shell 函数、循环、条件语句、命令替换 `$()` — 这些是 shell 脚本特性，不是 AI Agent 需要的
- **受控作业管理** — Phase 11 提供 `spawn`/`jobs`/`wait`/`kill`，但仅限外部进程且受策略约束（非传统 shell 的 bg/fg 模型）
- **问题流优先于日志流** — AI 默认消费 `problems` 和结构化诊断，不默认消费整段构建日志
- **history 仅面向 session 复盘** — 不承担审计职责，不默认提供复杂重放语法
- **路径隔离**: 所有路径始终保持在工作区根目录内
- **内建版本控制** — 不依赖 Git，tsh 自带极简 VCS（见 Phase 7）
- **内建任务管理** — 提供极简 `todo` 命令，供 AI Agent 管理下一阶段动作（见 Phase 10）
- **不扩张为通用 IDE / OS** — 不内建网络工具箱、包管理器专用包装层、交互式 TUI、复杂 shell 脚本能力

---

### Phase 7: Built-in Version Control

**目标**: 提供一个极简的、无去中心化概念的内建版本控制系统。没有分支、没有远程、没有 staging area — 每次 commit 就是对整个工作区的全量快照。数据存储在 `.tsh/` 目录中。

**设计原则**
- **零配置** — 工作区即仓库，首次 commit 自动初始化
- **无 staging** — commit 时自动包含所有文件变更（add + commit 合一）
- **线性历史** — 无分支、无合并、无远程
- **快照模型** — 每个 commit 存储变更文件的完整副本（非 delta）

**7.1 — 命令**

| Command | Signature | Behavior |
|---|---|---|
| `commit "message"` | 1 arg (message) | 快照当前工作区所有变更并提交。首次执行自动初始化 `.tsh/` |
| `log` | 0 args, `-n N`(default 20), `--oneline`, `--json`, `--xml` | 显示提交历史（从新到旧） |
| `status` | 0 args | 显示工作区相对于最近一次 commit 的变更（added/modified/deleted） |
| `show <ref>` | 1 arg, `--stat` | 显示某次 commit 的详细信息和 diff。ref 为序号或 hash 前缀 |
| `revert <ref>` | 1 arg, `--dry-run` | 将工作区恢复到指定 commit 的状态 |
| `diff-commit [ref1] [ref2]` | 0-2 args | 无参数: 工作区 vs 最新 commit。1 个参数: 工作区 vs ref。2 个参数: ref1 vs ref2 |

**ref 语法**: `@` = 最新 commit, `@~1` = 上一个, `@~N` = 往前 N 个, `abc123` = hash 前缀匹配, `#3` = 第 3 次 commit。

**7.2 — 存储结构**

```
.tsh/
  config                — 版本控制元数据 (JSON)
  commits/
    0001.json           — commit 元数据 (hash, message, timestamp, files)
    0001/               — 该 commit 的变更文件快照
      src/main.rs
      Cargo.toml
    0002.json
    0002/
      ...
```

`NNNN.json` 格式:
```json
{
  "id": 1,
  "hash": "a1b2c3d4",
  "message": "implement parser",
  "timestamp": "2026-03-17T10:30:00Z",
  "files": {
    "added": ["src/parser.rs"],
    "modified": ["src/main.rs", "Cargo.toml"],
    "deleted": []
  }
}
```

`config` 格式:
```json
{
  "head": 2,
  "total_commits": 2
}
```

**7.3 — 典型工作流**

```bash
# AI 开始工作前，先提交当前状态
commit "baseline before refactor"

# 进行一系列编辑...
replace src/main.rs 10 20 "new code"
write src/helper.rs "fn help() {}"

# 查看做了什么改动
status
# Output:
#   modified: src/main.rs
#   added:    src/helper.rs

# 满意后提交
commit "refactor main and add helper"

# 查看历史
log
# Output:
#   #2  a1b2c3d4  refactor main and add helper      2026-03-17 10:35:00
#   #1  e5f6a7b8  baseline before refactor           2026-03-17 10:30:00

# 发现问题，回退
revert @~1

# 对比两个版本
diff-commit #1 #2
```

**7.4 — JSON/XML 输出**

```bash
commit "msg" --json
# {"id": 3, "hash": "f1e2d3c4", "message": "msg", "files_changed": 5}

status --json
# {"added": ["new.rs"], "modified": ["main.rs"], "deleted": []}

log --json
# [{"id": 2, "hash": "a1b2c3d4", "message": "...", "timestamp": "..."}]

log --xml
# <result><commits><commit id="2" hash="a1b2c3d4"><message>...</message></commit></commits></result>
```

**7.5 — 忽略规则**

默认忽略: `.tsh/`, `target/`, `.git/`, 以及 `.gitignore` 中列出的文件。
可通过 `.tshignore` 追加忽略规则（语法同 `.gitignore`）。

**Relevant files**
- 新建 `src/vcs.rs` — 版本控制核心逻辑（快照、比较、存储）
- 新建 `src/builtins/vcs.rs` — commit, log, status, show, revert, diff-commit 命令
- [src/capability.rs](src/capability.rs) — `.tsh/` 目录对用户命令不可见、不可直接操作

**Dependencies**: 无新依赖（hash 用 stdlib 实现简单的 checksum 即可）

---

### Phase 8: Output Multiplexing & Schema

**目标**: 在所有命令上统一支持 Text/JSON/XML 三种输出协议，并保证 schema 稳定、可版本化。

**8.1 — 全局输出协议**
- `--json` 与 `--xml` 互斥；都未指定时为文本模式
- `TSH_OUTPUT` 提供默认输出模式，可被命令行 flag 覆盖
- 文本用于人读，JSON/XML 用于 agent 解析

**8.2 — Schema 版本**
- JSON 根级附加 `"schema_version": "1"`
- XML 根节点附加 `schema_version="1"`
- 若未来破坏兼容，升级为 v2 并保留 v1 一段时间

**8.3 — 输出一致性约束**
- 同一命令在 JSON 与 XML 下字段语义一一对应
- 所有路径字段统一工作区相对路径
- 时间统一 ISO-8601 UTC

**Relevant files**
- 新建 `src/output.rs` — Text/JSON/XML 渲染与 schema 版本控制
- 新建 `src/typed_value.rs` — 参数类型系统与类型转换

**Dependencies**: `quick-xml`（XML 序列化）

---

### Phase 9: Ripgrep Native Integration

**目标**: 直接集成 ripgrep（MIT OR Unlicense），以获得高性能搜索和成熟 CLI 语义；`grep`/`rg` 作为同一命令的两个入口。

**9.1 — 集成方式**
- 优先采用 ripgrep Rust crates 方式内嵌（`grep`, `grep-searcher`, `grep-printer`, `ignore`, `globset`）
- 保持 tsh 的 capability/policy 校验前置，确保不越权访问
- `grep` 与 `rg` 共享同一参数解析器和执行引擎

**9.2 — CLI 分层策略**
- **Core 兼容层（首发）**: 高频参数完整支持（pattern/path/context/glob/type/json/xml 等）
- **Advanced 延后层**: `--pre`, `--search-zip`, `--replace` 等高复杂或高风险选项按策略逐步放开
- `help grep --compat rg` 显示与 ripgrep 的差异清单

**9.3 — 退出码策略（对齐 rg）**
- `0`: 有匹配
- `1`: 无匹配
- `2`: 发生错误

---

### Phase 10: Todo Manager For AI Agent

**目标**: 提供一个足够简单、类似常见 todo CLI 的任务管理命令，帮助 AI Agent 记录“下一阶段要做什么”。数据存储在工作区内 `./tsh/`。

**设计原则**
- **单命令入口** — 统一使用 `todo`，通过子命令完成全部操作
- **轻量状态机** — `todo|doing|done` 三态即可
- **可脚本化** — 默认文本可读，`--json`/`--xml` 机器可读
- **零外部依赖** — 不依赖 Git，不依赖远程服务

**10.1 — 命令语法**

```bash
todo add "实现 parser 的转义序列" --prio high --next
todo list --status todo --limit 20
todo do 3
todo done 3
todo edit 3 --title "实现 parser 转义 + 单测"
todo rm 7
todo next
todo clear --done
```

| Subcommand | Signature | Behavior |
|---|---|---|
| `todo add <title>` | `--prio <low|med|high>` `--next` | 新增任务，返回 id。`--next` 将其提升为下一步 |
| `todo list` | `--status <todo|doing|done|all>` `--limit N` `--json` `--xml` | 列出任务 |
| `todo do <id>` |  | 将任务标记为 doing |
| `todo done <id>` |  | 将任务标记为 done，并记录完成时间 |
| `todo edit <id>` | `--title <text>` `--prio <...>` | 修改任务标题或优先级 |
| `todo rm <id>` |  | 删除任务 |
| `todo next` |  | 返回建议下一步任务（优先 `doing`，否则最高优先级 `todo`） |
| `todo clear --done` |  | 清理所有已完成任务 |

**10.2 — 存储结构 (`./tsh`)**

```
./tsh/
  todo.json
```

`todo.json`:
```json
{
  "schema_version": "1",
  "next_id": 4,
  "items": [
    {
      "id": 1,
      "title": "实现 parser 的转义序列",
      "status": "done",
      "priority": "high",
      "created_at": "2026-03-17T10:30:00Z",
      "updated_at": "2026-03-17T10:40:00Z",
      "done_at": "2026-03-17T10:40:00Z"
    },
    {
      "id": 2,
      "title": "补充 grep 参数表",
      "status": "doing",
      "priority": "med",
      "created_at": "2026-03-17T10:41:00Z",
      "updated_at": "2026-03-17T10:42:00Z",
      "done_at": null
    }
  ]
}
```

**10.3 — 输出格式**

文本:
```text
[doing] #2 (med) 补充 grep 参数表
[todo ] #3 (high) 设计 todo 命令
[done ] #1 (high) 实现 parser 的转义序列
```

JSON:
```json
{"items":[{"id":2,"status":"doing","priority":"med","title":"补充 grep 参数表"}]}
```

XML:
```xml
<result schema_version="1">
  <items>
    <item id="2" status="doing" priority="med">
      <title>补充 grep 参数表</title>
    </item>
  </items>
</result>
```

**10.4 — 与现有能力协同**
- 与 `inspect` 集成：显示当前 todo 统计（todo/doing/done 数量）
- 与 `help` 集成：`help todo` 输出完整子命令签名
- 与策略系统协同：仅允许在工作区内访问 `./tsh/todo.json`

**Relevant files**
- 新建 `src/builtins/todo.rs` — `todo` 子命令解析与执行
- 新建 `src/todo_store.rs` — `./tsh/todo.json` 读写与 schema 校验
- [src/builtins/info.rs](src/builtins/info.rs) — `inspect` 增加 todo 摘要

**Dependencies**: 无新增依赖（复用现有 JSON/XML 输出层）

---

### Phase 11: External Process Toolkit

**目标**: 提供安全、可观测、有资源上限的外部进程管理能力。AI Agent 需要运行编译器、测试框架等外部工具，但必须在超时、输出封顶、并发上限等安全约束下执行。

**设计原则**
- **策略前置** — 任何外部进程启动前先检查 `.tsh-policy.toml` 允许列表
- **资源封顶** — 超时、输出上限、并发上限均有默认值，命令行可覆盖但不可超过策略上限
- **可观测** — 所有进程启动/结束/超时/中止均记入审计日志
- **三层架构** — Core Execution → Pipeline & Batch → Safety & Observability

**11.1 — Layer 1: Core Execution**

| Command | Signature | Behavior |
|---|---|---|
| `run <program> [args...]` | `--timeout <dur>`(default 30s) `--env KEY=VAL` `--cwd <path>` `--stdin <text>` | 同步执行外部命令，阻塞直到完成或超时 |
| `spawn <program> [args...]` | `--timeout <dur>`(default 5m) `--env KEY=VAL` `--cwd <path>` `--tag <name>` | 异步启动外部命令，返回 job id，不阻塞 |
| `jobs` | `--all` `--json` `--xml` | 列出当前所有活跃的后台进程 |
| `wait <id>` | `--timeout <dur>`(default 5m) | 等待指定后台进程完成，返回其输出和退出码 |
| `kill <id>` | `--signal <INT\|TERM\|KILL>`(default TERM) `--grace <dur>`(default 5s) | 终止指定后台进程。先发 signal，grace 之后强制 KILL |
| `sleep <dur>` | 1 arg | 阻塞指定时长，用于轮询节流与编排 |

`run` 输出格式:
```json
{"exit_code": 0, "stdout": "...", "stderr": "...", "duration_ms": 1234, "timed_out": false}
```

`spawn` 输出格式:
```json
{"job_id": 1, "pid": 12345, "program": "cargo", "args": ["build"], "tag": "build"}
```

**11.2 — Layer 2: Pipeline & Batch**

| Command | Signature | Behavior |
|---|---|---|
| `pipe <cmd1> -- <cmd2> [-- <cmd3>...]` | `--timeout <dur>` | 将多个外部命令串成管道（stdout→stdin），按策略检查每个程序 |
| `capture <program> [args...]` | `--timeout <dur>` `--split-lines` `--trim` | 类似 `run` 但只返回 stdout，适合嵌入其他命令使用 |
| `parallel <cmd>...` | `--max-jobs N`(default 8) `--fail-fast` `--timeout <dur>` | 并行执行多个命令，收集所有结果 |
| `retry <program> [args...]` | `--attempts N`(default 1) `--delay <dur>`(default 1s) `--backoff <linear\|exp>` `--timeout <dur>` | 带重试执行命令，遇到非零退出码自动重试 |
| `timeout <dur> <program> [args...]` | | 简写：等价于 `run --timeout <dur> <program> [args...]` |

`parallel` 输出格式:
```json
{
  "results": [
    {"index": 0, "cmd": "cargo check", "exit_code": 0, "stdout": "...", "duration_ms": 800},
    {"index": 1, "cmd": "cargo clippy", "exit_code": 1, "stdout": "...", "duration_ms": 1200}
  ],
  "total_ms": 1200,
  "succeeded": 1,
  "failed": 1
}
```

**11.3 — Layer 3: Safety & Observability**

| Command | Signature | Behavior |
|---|---|---|
| `proc-policy` | `--json` `--xml` | 显示当前策略中允许/禁止的外部命令清单和资源限额 |
| `ps-log` | `-n N`(default 50) `--json` `--xml` `--status <ok\|fail\|timeout\|killed>` | 查看外部进程执行日志（从审计日志中提取进程相关条目） |

**11.4 — 资源限额（默认值）**

| 参数 | 默认值 | 策略字段 |
|---|---|---|
| run 超时 | 30s | `[limits].run_timeout` |
| spawn/wait 超时 | 5m | `[limits].spawn_timeout` |
| 单进程输出上限 | 100MB | `[limits].max_output_size` |
| 最大并发进程 | 8 | `[limits].max_concurrent` |
| 管道最大深度 | 16 | `[limits].max_pipeline_depth` |
| retry 默认次数 | 1（不重试） | — |
| kill grace period | 5s | — |

策略文件中的 `[limits]` 节控制全局上限；命令行参数可以降低但不可超过策略上限。

**11.5 — 与现有阶段协同**

- **Phase 5 管道**: Phase 5 的 `|` 管道仅限 builtin 间；Phase 11 的 `pipe` 命令显式用于外部进程间管道，受策略检查
- **Phase 6 策略**: `run`/`spawn`/`pipe`/`parallel` 均前置检查 `.tsh-policy.toml` 的 `[external]` 节
- **Phase 6 审计**: 所有外部进程事件写入审计日志，`ps-log` 提供查询接口

**Relevant files**
- 新建 `src/process.rs` — 进程启动、超时、信号、输出捕获的核心逻辑
- 新建 `src/job_manager.rs` — 后台进程注册、查询、生命周期管理
- 新建 `src/builtins/process.rs` — run, spawn, jobs, wait, kill, capture, timeout 命令
- 新建 `src/builtins/proc_compose.rs` — pipe, parallel, retry 命令
- 新建 `src/builtins/proc_info.rs` — proc-policy, ps-log 命令

**Dependencies**: 无新增（Rust `std::process` + `std::thread` 即可）
