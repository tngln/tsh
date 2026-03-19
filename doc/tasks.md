# tsh Mainline MVP Tasks

## Overview

本文件将 [doc/plan.md](/c:/Projects/tsh/doc/plan.md) 转换为面向执行的主线 MVP backlog，用于把愿景、命令规格和架构方向整理成可实现、可追踪、可验收的任务。

文档职责边界如下：

- [doc/plan.md](/c:/Projects/tsh/doc/plan.md)：产品愿景、阶段规划、架构方向
- `doc/commands/**`：单个命令的行为与接口规格
- [doc/tasks.md](/c:/Projects/tsh/doc/tasks.md)：实施 backlog、依赖顺序、验收标准、测试要点
- [doc/plan_semantic.md](/c:/Projects/tsh/doc/plan_semantic.md)：独立的 AST / semantic search 后续规划，不纳入本文件主线

本文件不重复命令文档中的 flag、示例和输出细节；具体命令语义以 [doc/plan.md](/c:/Projects/tsh/doc/plan.md) 与 `doc/commands/**` 为准。

当前代码基线仍是最小 shell：`src/main.rs`、`src/shell.rs`、`src/parser.rs`、`src/capability.rs`、`src/builtins.rs`。因此首批任务必须先完成命令框架、输出模型和基础解析迁移，后续能力才能稳定挂载。

### Status Convention

- `- [ ]`：未开始
- `- [x]`：已完成

### Priority Convention

- `P0`：主线阻塞项；不完成则后续大量任务无法推进
- `P1`：MVP 核心能力；应在主线中完成
- `P2`：主线增强项；应进入首版 backlog，但可晚于前置闭环

### Task Convention

每个任务都使用稳定 ID，格式为 `T<group>.<index>`，例如 `T1.1`、`T3.4`。依赖仅引用任务 ID，不引用 phase 名称。每个任务都绑定至少一种可见交付物类别：

- `framework / command`
- `parser / output / policy / process`
- `tests / docs integration`

## Milestones

- `M1 可扩展命令框架落地`
  - 建立 `Command` 抽象、类型化参数、统一输出模式、基础帮助系统与 parser 增强
- `M2 AI 核心读写搜改闭环`
  - 补齐编辑原语、搜索导航、UTF-8 文本约束，形成最小“看结构 / 定位 / 修改”闭环
- `M3 Shell 可组合性成型`
  - 增加文件管理、管道、重定向、命令链接、glob、环境变量、history 与文本处理原语
- `M4 策略治理与外部执行闭环`
  - 引入 `.tsh-policy.toml`、审计日志、非交互模式、外部进程工具与 diagnostics
- `M5 Agent 辅助能力补齐`
  - 完成内建 VCS、todo 等面向 AI agent 的增强能力

## Tasks

### Foundation

- [x] `T1.1` 建立 `Command` trait、`CommandSignature` 与命令注册表
  - Priority: `P0`
  - Deliverables: `framework / command`
  - Goal: 用统一命令抽象替换当前 `builtins.rs` 中的硬编码分发逻辑，为后续所有 builtin 提供稳定挂载点。
  - Depends on: `none`
  - Scope: 引入 `Command` trait、签名数据结构、注册表与执行入口；让 shell 通过注册表查找并执行命令；明确 builtin 与外部命令分派边界；不在本任务内完成所有命令迁移。
  - Acceptance:
    - shell 不再依赖单个 `match` 分发所有命令
    - 每个已迁移命令都能声明名称、描述、参数和示例等签名元数据
    - 命令执行入口能返回统一结果类型，而非直接散落打印
  - Tests:
    - 单测覆盖命令注册、查找、重复命名冲突
    - 集成测试覆盖至少一个 builtin 的完整 dispatch

- [x] `T1.2` 建立统一参数类型系统与解析结果模型
  - Priority: `P0`
  - Deliverables: `framework / command`, `parser / output / policy / process`
  - Goal: 让命令在解析阶段获得强类型参数，避免每个命令手写字符串转型和错误信息。
  - Depends on: `T1.1`
  - Scope: 定义 `ArgType`、typed value、位置参数和 flag 的解析结果；自动生成参数校验错误；先覆盖主线所需基础类型，不扩展 AST 专用类型。
  - Acceptance:
    - 命令可声明 `Path`、`Int`、`Bool`、`Enum`、`Duration` 等参数类型
    - 参数错误会包含参数名、期望类型、实际值和修复提示
    - 已迁移命令不再自行解析整数行号等基础类型
  - Tests:
    - 单测覆盖各基础类型成功与失败解析
    - 集成测试覆盖 flag、positionals、默认值和互斥校验

- [x] `T1.3` 建立统一输出模型与全局 `--json` / `--xml`
  - Priority: `P0`
  - Deliverables: `framework / command`, `parser / output / policy / process`
  - Goal: 为所有命令提供稳定的 Text / JSON / XML 三种输出协议。
  - Depends on: `T1.1`
  - Scope: 定义 `Output`、`OutputMode`、全局输出 flag 与 `TSH_OUTPUT`；实现基础文本、JSON、XML 渲染；不在本任务内补齐每个命令的最终 schema。
  - Acceptance:
    - shell 能识别全局 `--json` 与 `--xml`
    - 至少文本、表格、结构化行流三类输出可统一渲染
    - 输出模式能被帮助系统和 builtin 共用
  - Tests:
    - 单测覆盖 flag 互斥和环境变量覆盖顺序
    - 集成测试覆盖同一命令在 text/json/xml 下的基础输出

- [x] `T1.4` 迁移现有核心 builtin 到新框架
  - Priority: `P0`
  - Deliverables: `framework / command`, `tests / docs integration`
  - Goal: 让现有最小 shell 能在新框架上稳定运行，作为后续迭代基线。
  - Depends on: `T1.1`, `T1.2`, `T1.3`
  - Scope: 迁移 `pwd`、`cd`、`ls`、`cat`、`read`、`echo`、`which`、`inspect`、`help`、`exit`；调整帮助和输出接入新模型；不在本任务内新增新命令族。
  - Acceptance:
    - 现有 builtin 都通过新注册表运行
    - `ls` 至少能返回结构化表格数据
    - `help` 能基于签名元数据展示命令概览
  - Tests:
    - 集成测试覆盖现有 builtin 基本路径
    - 回归测试覆盖当前 README 中列出的最小功能

- [x] `T1.5` 增强 parser：转义、引号与全局 flag 预处理
  - Priority: `P1`
  - Deliverables: `parser / output / policy / process`
  - Goal: 让命令行解析支持主线所需的基础语法增强，并为后续管道与 heredoc 铺路。
  - Depends on: `T1.2`, `T1.3`
  - Scope: 补充双引号内转义序列、保留现有单引号语义、剥离全局输出 flag；不在本任务内实现完整 shell 组合语法。
  - Acceptance:
    - 双引号内支持 `\n`、`\t`、`\r`、`\\`、`\"`
    - 全局输出 flag 不会污染命令自身参数
    - 错误消息能定位常见解析失败场景
  - Tests:
    - 单测覆盖转义、空字符串、未闭合引号
    - 集成测试覆盖带 `--json` 的命令解析

- [x] `T1.6` 建立帮助系统与命令 schema 导出基础
  - Priority: `P1`
  - Deliverables: `framework / command`, `tests / docs integration`
  - Goal: 让 `help` 成为命令签名、示例和全局输出协议的统一入口。
  - Depends on: `T1.1`, `T1.2`, `T1.3`, `T1.4`
  - Scope: 支持 `help`、`help <command>`、`help --list`，并预留 `help --json` 的 schema 导出形态；不要求一次性覆盖后续所有命令细节。
  - Acceptance:
    - `help` 能列出已注册命令
    - `help <command>` 能显示参数、flag、示例
    - 帮助内容来源于命令签名而非手写散文
  - Tests:
    - 单测覆盖未知命令、列表输出、单命令帮助
    - 文档一致性检查：至少抽查现有命令帮助与 `doc/commands/**` 不冲突

### Core Editing & Search

- [x] `T2.1` 建立 UTF-8 文本 I/O 约束与统一编码错误
  - Priority: `P0`
  - Deliverables: `parser / output / policy / process`, `tests / docs integration`
  - Goal: 将 “UTF-8 Everywhere” 落成共享底层能力，避免文本命令各自处理编码。
  - Depends on: `T1.3`, `T1.4`
  - Scope: 抽出文本读取/写入辅助层；统一处理非 UTF-8 输入、路径与 offset 错误；让 `cat`、`read` 和后续编辑命令复用；不提供编码转换功能。
  - Acceptance:
    - 文本命令只接受并输出 UTF-8
    - 非 UTF-8 文件返回统一 `InvalidEncoding` 风格错误
    - 现有 `cat` / `read` 切换到共享实现
  - Tests:
    - 单测覆盖 UTF-8 正常读取与非 UTF-8 失败
    - 集成测试覆盖带行号读取和编码错误提示

- [ ] `T2.2` 实现基础编辑原语：`write` / `insert` / `replace` / `delete`
  - Priority: `P0`
  - Deliverables: `framework / command`, `tests / docs integration`
  - Goal: 提供 AI agent 最核心的精确文件编辑能力。
  - Depends on: `T1.2`, `T1.3`, `T2.1`
  - Scope: 实现四个编辑命令、行号规则、`--dry-run`、结构化结果；先支持 inline content 与 `--stdin`；heredoc 入口可在后续补齐。
  - Acceptance:
    - 命令可对工作区内 UTF-8 文件进行可预期的行级编辑
    - 编辑结果包含 path、action、行数变化等结构化字段
    - 参数冲突与越界情况返回稳定错误
  - Tests:
    - 单测覆盖插入、替换、删除边界行
    - 集成测试覆盖创建新文件、覆盖文件、`--dry-run`

- [x] `T2.3` 实现 `undo` 与单文件一级回滚
  - Priority: `P1`
  - Deliverables: `framework / command`, `tests / docs integration`
  - Goal: 为编辑命令提供最小可用的撤销能力，降低 agent 修改风险。
  - Depends on: `T2.2`
  - Scope: 为编辑命令保存上一版本快照；实现 `undo <path>`；先支持单文件一级撤销，不做跨会话持久化。
  - Acceptance:
    - 最近一次编辑后可对该文件执行 `undo`
    - 未编辑过的文件会返回明确错误
    - 回滚结果与普通编辑一样可结构化输出
  - Tests:
    - 单测覆盖连续编辑后仅回滚最后一次
    - 集成测试覆盖替换后撤销、删除后撤销

- [x] `T2.4` 实现 `patch` 与 `apply-edits`
  - Priority: `P1`
  - Deliverables: `framework / command`, `tests / docs integration`
  - Goal: 提供适合大段修改与批量编辑的第二种编辑入口。
  - Depends on: `T2.2`
  - Scope: 支持 unified diff 应用、`--stdin`、`--dry-run`、批量 JSON 编辑事务；保证批量编辑全成或全回滚。
  - Acceptance:
    - `patch` 能应用工作区内文件的 unified diff
    - `apply-edits` 能按计划批量执行并在失败时回滚
    - 两个命令都能输出结构化结果
  - Tests:
    - 单测覆盖 patch 命中、失败和 fuzz 处理
    - 集成测试覆盖多文件批量编辑事务

- [x] `T2.5` 实现 `grep` / `rg` 主线版本
  - Priority: `P0`
  - Deliverables: `framework / command`, `tests / docs integration`
  - Goal: 提供 AI 友好的高频文本搜索入口，替代大量整文件读取。
  - Depends on: `T1.2`, `T1.3`, `T2.1`
  - Scope: 支持主线路径搜索、行号、上下文、glob、固定字符串、大小写策略、JSON/XML 输出；`grep` 与 `rg` 共享入口；高风险或复杂选项可延后。
  - Acceptance:
    - 文本模式默认输出相对路径与行号
    - JSON/XML 模式输出稳定匹配记录
    - 搜索遵守工作区边界和忽略规则
  - Tests:
    - 单测覆盖 pattern、glob、context 与排序基础行为
    - 集成测试覆盖有匹配、无匹配、错误三类退出语义

- [x] `T2.6` 实现 `find`、`tree` 与目录导航增强
  - Priority: `P1`
  - Deliverables: `framework / command`, `tests / docs integration`
  - Goal: 为 agent 提供低上下文的文件集发现与目录结构浏览能力。
  - Depends on: `T1.3`, `T1.4`
  - Scope: 实现 `find`、`tree`，并补齐导航相关输出一致性；支持深度、类型、扩展名与基础忽略；不在本任务内实现 AST 层结构浏览。
  - Acceptance:
    - `find` 能按名称、类型、扩展名、深度过滤
    - `tree` 能输出文本树与嵌套结构化结果
    - 所有路径都保持工作区相对表示
  - Tests:
    - 集成测试覆盖不同深度和过滤条件
    - 回归测试覆盖根目录与子目录展示

- [x] `T2.7` 实现 `outline` 与 `diff`
  - Priority: `P1`
  - Deliverables: `framework / command`, `tests / docs integration`
  - Goal: 补齐搜索阶段的结构概览与差异比较能力。
  - Depends on: `T1.3`, `T2.1`
  - Scope: 实现基于文本/规则的 `outline` MVP 和文件级 `diff`；保证输出稳定、低歧义；不把 `outline` 扩展为 AST 搜索。
  - Acceptance:
    - `outline` 能给出 top-level 结构概要并支持结构化输出
    - `diff` 能输出 unified diff 与结构化 hunk 数据
    - 两个命令都遵守工作区边界
  - Tests:
    - 集成测试覆盖常见源码文件 outline
    - 单测或快照测试覆盖 diff hunk 输出

### Filesystem & Composition

- [x] `T3.1` 实现文件管理命令族：`mkdir` / `touch` / `cp` / `mv` / `rm`
  - Priority: `P1`
  - Deliverables: `framework / command`, `tests / docs integration`
  - Goal: 提供工作区内完整的基础文件操作能力。
  - Depends on: `T1.2`, `T1.3`, `T2.1`
  - Scope: 实现创建、复制、移动、删除及 `--dry-run`；所有操作前做能力校验；不在本任务内实现版本化撤销。
  - Acceptance:
    - 目录与文件操作都受工作区边界约束
    - 危险操作能明确显示目标和失败原因
    - 文本与结构化输出都可描述变更结果
  - Tests:
    - 集成测试覆盖文件、目录、递归与拒绝越界
    - 回归测试覆盖 `rm -r` 与 `cp -r` 的基本语义

- [ ] `T3.2` 实现文件查看与元数据命令族：`head` / `tail` / `wc` / `stat` / `checksum` / `path`
  - Priority: `P1`
  - Deliverables: `framework / command`, `tests / docs integration`
  - Goal: 为 agent 提供更低成本的文件查看与元数据读取入口。
  - Depends on: `T1.3`, `T2.1`
  - Scope: 实现上述命令并接入统一输出层；`head` / `tail` 支持文件与 stdin 双模式；不在本任务内加入复杂路径表达式语言。
  - Acceptance:
    - 文本查看命令能保留行号与相对路径约束
    - 元数据命令能输出稳定字段
    - `path` 子命令具备基础拆解与规范化能力
  - Tests:
    - 单测覆盖字节数、行数、路径拆解
    - 集成测试覆盖 stdin 与文件两种输入模式

- [ ] `T3.3` 实现 shell 组合语法：管道、重定向、命令链接
  - Priority: `P0`
  - Deliverables: `parser / output / policy / process`, `framework / command`
  - Goal: 让 builtin 能形成可组合命令流，减少外部工具依赖。
  - Depends on: `T1.5`, `T2.2`, `T2.5`, `T3.2`
  - Scope: 支持 builtin 间 `|`、`>`、`>>`、`&&`、`||`、`;`；建立执行模型和 exit code 传播；不在本任务内支持外部进程管道。
  - Acceptance:
    - builtin 输出可作为后续命令 stdin
    - 链接操作遵守成功/失败短路规则
    - 重定向写入同样受工作区边界约束
  - Tests:
    - 集成测试覆盖 `grep | wc`、失败短路和追加写入
    - 单测覆盖解析优先级与语法错误

- [ ] `T3.4` 实现 glob 展开与工作区内路径扩展
  - Priority: `P1`
  - Deliverables: `parser / output / policy / process`
  - Goal: 让命令可以安全地批量匹配文件，而不暴露 shell 注入面。
  - Depends on: `T1.5`, `T3.3`
  - Scope: 支持 `*`、`**`、`?`、字符类和基础集合扩展；仅展开工作区内路径；不做变量中的 glob 展开。
  - Acceptance:
    - glob 结果稳定、可预测，并保持相对路径语义
    - 未匹配时行为明确且一致
    - 展开不会越出工作区
  - Tests:
    - 单测覆盖常见 glob 语法
    - 集成测试覆盖递归匹配与空匹配

- [ ] `T3.5` 实现 `env`、变量展开与注释
  - Priority: `P1`
  - Deliverables: `parser / output / policy / process`, `framework / command`
  - Goal: 提供最小 session 级环境管理与命令行变量展开能力。
  - Depends on: `T1.5`, `T3.3`
  - Scope: 实现 `env` 命令、`$VAR` / `${VAR}` / `$?` 展开、行内和整行注释；不实现脚本控制流。
  - Acceptance:
    - session 内变量可查看、设置、删除
    - 变量在非引号和双引号内展开
    - 注释不会破坏合法命令解析
  - Tests:
    - 单测覆盖展开边界和转义交互
    - 集成测试覆盖 `$?` 与 `env VAR=value`

- [ ] `T3.6` 实现 `history`
  - Priority: `P2`
  - Deliverables: `framework / command`, `tests / docs integration`
  - Goal: 为交互式 shell 提供 session 级复盘入口。
  - Depends on: `T3.3`
  - Scope: 记录顶层命令历史，支持查看、过滤、限制数量与清空；不提供复杂重放语法。
  - Acceptance:
    - 历史记录包含命令、序号、退出码和耗时
    - `history <n>`、`history --grep`、`history --clear` 可用
    - 历史与审计日志职责区分清晰
  - Tests:
    - 集成测试覆盖过滤和清空
    - 回归测试覆盖空历史与单条历史

- [ ] `T3.7` 实现文本处理原语：`sort` / `uniq` / `where`
  - Priority: `P1`
  - Deliverables: `framework / command`, `tests / docs integration`
  - Goal: 为管道提供最小而稳定的文本/结构化过滤能力。
  - Depends on: `T3.3`
  - Scope: 支持文本行流排序、去重和固定谓词过滤；`where` 兼顾文本行与结构化行；不引入通用表达式语言。
  - Acceptance:
    - 三个命令都可消费 stdin
    - `where` 能按字段与基础谓词过滤结构化输入
    - 输出模式与其他 builtin 保持一致
  - Tests:
    - 单测覆盖排序、去重和字段比较
    - 集成测试覆盖 `grep | sort | uniq` 和结构化过滤

- [ ] `T3.8` 实现 `test` 条件原语与 stdin 消费契约收口
  - Priority: `P2`
  - Deliverables: `framework / command`, `tests / docs integration`
  - Goal: 为命令链接提供明确的真假判断入口，并统一命令是否消费 stdin 的规则。
  - Depends on: `T3.3`, `T3.7`
  - Scope: 实现 `test` 支持的最小子集；明确若干命令在有无 path 参数时的 stdin 行为；不引入复杂条件语法。
  - Acceptance:
    - `test` 返回 0/1/2 三态退出码
    - 文档化并实现主要命令的 stdin 消费契约
    - 未使用 stdin 的命令可给出稳定提示
  - Tests:
    - 单测覆盖文件存在、字符串空非空与等值比较
    - 集成测试覆盖 `test ... && ...` / `|| ...`

### Governance & Execution

- [ ] `T4.1` 引入 `.tsh-policy.toml` 与策略加载模型
  - Priority: `P0`
  - Deliverables: `parser / output / policy / process`, `tests / docs integration`
  - Goal: 用文件化策略替代仅靠环境变量的简单 allowlist，形成可配置治理基础。
  - Depends on: `T1.3`, `T1.4`
  - Scope: 实现策略文件解析、外部命令 allow/deny、路径 writable/read_only/deny 与基础 limits；保留环境变量作为 fallback；不在本任务内实现完整进程工具链。
  - Acceptance:
    - shell 启动时能读取并应用 `.tsh-policy.toml`
    - 路径和外部命令检查不再只依赖 `TSH_ALLOW_EXTERNAL`
    - 缺失或错误策略时有明确失败/回退行为
  - Tests:
    - 单测覆盖配置解析和优先级
    - 集成测试覆盖允许、拒绝和只读路径场景

- [ ] `T4.2` 实现审计日志基础
  - Priority: `P1`
  - Deliverables: `parser / output / policy / process`
  - Goal: 为关键命令和后续外部进程提供可追溯事件流。
  - Depends on: `T4.1`
  - Scope: 引入 JSONL 审计写入、命令执行记录、耗时与退出码；先覆盖 builtin 与核心执行入口；不要求本任务内建复杂查询命令。
  - Acceptance:
    - 可通过环境变量或默认位置启用审计日志
    - 日志记录包含时间、命令、参数、退出码和耗时
    - 失败命令也会写入审计条目
  - Tests:
    - 集成测试覆盖日志写入与基本字段
    - 回归测试覆盖日志路径不可写时的行为

- [ ] `T4.3` 实现非交互执行入口：`-c` / `--batch` / `--stdin`
  - Priority: `P1`
  - Deliverables: `framework / command`, `tests / docs integration`
  - Goal: 让 tsh 除 REPL 外也能以单命令和批处理模式运行。
  - Depends on: `T1.4`, `T3.3`
  - Scope: 支持三种非交互入口与统一退出码；与策略、审计、输出模式联动；不在本任务内处理复杂脚本语法。
  - Acceptance:
    - `tsh -c "..."` 可执行单命令
    - `tsh --batch file` 与 `tsh --stdin` 能处理多条命令
    - 非交互模式复用同一解析与执行引擎
  - Tests:
    - 集成测试覆盖三种入口
    - 回归测试覆盖第一条命令失败后的退出行为

- [ ] `T4.4` 实现外部进程核心：`run` / `spawn` / `jobs` / `wait` / `kill` / `sleep`
  - Priority: `P0`
  - Deliverables: `framework / command`, `parser / output / policy / process`
  - Goal: 提供受策略和资源限制约束的外部进程执行能力。
  - Depends on: `T4.1`, `T4.2`, `T4.3`
  - Scope: 实现同步执行、异步任务、等待、终止、超时与基础作业管理；接入策略检查和审计；不在本任务内实现外部进程编排命令。
  - Acceptance:
    - 所有外部进程启动前都通过策略检查
    - 支持超时、输出捕获、退出码与作业状态查询
    - 关键进程事件写入审计日志
  - Tests:
    - 集成测试覆盖成功、失败、超时、kill、wait
    - 回归测试覆盖被策略拒绝与作业不存在

- [ ] `T4.5` 实现外部进程编排：`capture` / `timeout` / `pipe` / `parallel` / `retry`
  - Priority: `P1`
  - Deliverables: `framework / command`, `parser / output / policy / process`
  - Goal: 为 AI agent 提供受控的外部工具编排能力，而不暴露通用 shell 风险。
  - Depends on: `T4.4`
  - Scope: 实现外部进程管道、并行、重试与便捷包装命令；对每个参与程序进行策略检查；不与 builtin 管道混用成隐式复杂执行图。
  - Acceptance:
    - `parallel` 能汇总多命令结果并报告失败数量
    - `pipe` 能显式串联多个外部命令
    - `retry` 和 `timeout` 语义稳定且受策略限制
  - Tests:
    - 集成测试覆盖 fail-fast、超时和多命令结果汇总
    - 回归测试覆盖策略拒绝某个子命令时的失败路径

- [ ] `T4.6` 实现 `proc-policy` 与 `ps-log`
  - Priority: `P2`
  - Deliverables: `framework / command`, `tests / docs integration`
  - Goal: 为外部进程治理与执行历史提供可观察入口。
  - Depends on: `T4.1`, `T4.2`, `T4.4`
  - Scope: 输出当前进程策略摘要和进程执行日志视图；`ps-log` 从审计日志提取进程相关事件；不在本任务内做复杂检索 DSL。
  - Acceptance:
    - `proc-policy` 能显示允许/禁止命令和关键 limits
    - `ps-log` 能按状态和条数过滤
    - 输出支持 text/json/xml
  - Tests:
    - 集成测试覆盖日志筛选
    - 回归测试覆盖无日志与空策略场景

- [ ] `T4.7` 实现 diagnostics 闭环：`problems` / `problems list` / `problems show` / `problems clear`
  - Priority: `P1`
  - Deliverables: `framework / command`, `parser / output / policy / process`, `tests / docs integration`
  - Goal: 将外部工具长日志压缩成统一问题流，供 AI agent 低成本消费。
  - Depends on: `T2.5`, `T4.4`
  - Scope: 建立统一 problem schema、问题缓存与基础解析器；首发优先支持 rustc / cargo check / cargo clippy / cargo test；不要求覆盖所有工具生态。
  - Acceptance:
    - 已知工具输出可自动提取为统一问题项
    - `problems` 系列命令能查看摘要、列表和详情
    - 问题项保留 path、span、message、tool 与来源 run id
  - Tests:
    - 单测覆盖已知日志格式解析
    - 集成测试覆盖从 `run cargo check` 到 `problems list` 的闭环

### Product Extensions

- [ ] `T5.1` 实现内建 VCS 存储与引用解析基础
  - Priority: `P1`
  - Deliverables: `parser / output / policy / process`
  - Goal: 为内建版本控制建立最小快照模型和 ref 解析能力。
  - Depends on: `T2.2`, `T3.1`, `T4.1`
  - Scope: 建立 `.tsh/` 存储结构、提交元数据、快照持久化与 ref 语法解析；先完成核心模型，不直接暴露全部用户命令。
  - Acceptance:
    - 可存储工作区快照与提交元数据
    - 支持 `@`、`@~N`、hash 前缀、`#N` 等 ref 解析
    - `.tsh/` 路径受策略和 capability 特殊保护
  - Tests:
    - 单测覆盖 ref 解析与快照索引
    - 集成测试覆盖初始化与忽略规则基础行为

- [ ] `T5.2` 实现内建 VCS 命令：`commit` / `log` / `status` / `show` / `revert` / `diff-commit`
  - Priority: `P1`
  - Deliverables: `framework / command`, `tests / docs integration`
  - Goal: 提供不依赖 Git 的最小版本控制闭环。
  - Depends on: `T5.1`, `T2.7`
  - Scope: 实现提交、状态查看、历史、展示、回退与提交间比较；不扩展分支、远程和 staging area。
  - Acceptance:
    - 首次提交可自动初始化存储
    - 工作区变更可相对最近提交显示 added/modified/deleted
    - 所有 VCS 命令都支持统一输出模式
  - Tests:
    - 集成测试覆盖 baseline commit、status、revert、diff-commit
    - 回归测试覆盖空仓库与无匹配 ref

- [ ] `T5.3` 实现 todo 存储与 `todo` 命令
  - Priority: `P2`
  - Deliverables: `framework / command`, `tests / docs integration`
  - Goal: 提供面向 AI agent 的轻量任务管理能力。
  - Depends on: `T1.6`, `T3.1`
  - Scope: 实现 `todo add/list/do/done/edit/rm/next/clear` 与工作区内存储；与 `inspect` 做基础联动；不做多用户同步和复杂过滤。
  - Acceptance:
    - todo 数据可持久化在工作区内
    - 支持三态流转和下一步任务推荐
    - `inspect` 能展示基础 todo 摘要
  - Tests:
    - 集成测试覆盖任务增删改查与状态流转
    - 回归测试覆盖空列表、非法 id 和 `clear --done`

## Deferred / Not In This File

以下内容明确不纳入本文件主线 backlog：

- [doc/plan_semantic.md](/c:/Projects/tsh/doc/plan_semantic.md) 中的 AST / semantic search 主线
- 超出 [doc/plan.md](/c:/Projects/tsh/doc/plan.md) 范围的网络工具箱、包管理器专用包装层、复杂脚本能力
- shell 函数、循环、条件语句、命令替换 `$()`、通用表达式语言
- 完整 LSP 替代品、跨仓库语义索引、data-flow / whole-program analysis

若后续要推进 AST / semantic search，建议单独维护 `tasks-semantic.md`，或在该规划成熟后新增独立 backlog，而不是直接混入主线 MVP 任务单。

## Review Checklist For This File

- 能从 `T1.x` 到 `T5.x` 读出明确主线，不需要回推 phase 依赖
- 每个任务都能回答“为什么现在做”“做完算什么完成”“怎么验证”
- 依赖链仅通过稳定任务 ID 表达
- 任务粒度足够让单个工程师或单个 agent 在一轮中完成
- 任务描述不与 `doc/commands/**` 重复冲突
- 当前最小代码基线与首批任务起点保持一致
