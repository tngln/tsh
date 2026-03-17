# `inspect` — 显示 tsh 运行时状态

## Synopsis

```
inspect
```

## Description

输出 tsh 当前运行时状态摘要，包括：

- 工作区根目录
- 当前工作目录
- 策略文件路径及加载状态
- 输出模式（Text/JSON/XML）
- 已加载的命令数量
- VCS 状态（commit 数量、当前 head）
- Todo 统计（todo/doing/done 数量）
- 活跃的后台进程数

面向调试和状态确认，AI Agent 可以在开始工作前调用以了解环境。

## Arguments

无。

## Flags

无（仅全局 `--json`/`--xml`）。

## Output

### Text
```
tsh runtime
  workspace:  /home/user/project
  cwd:        src/builtins
  policy:     .tsh-policy.toml (loaded)
  output:     text
  commands:   42
  vcs:        3 commits, head=#3
  todo:       2 todo, 1 doing, 5 done
  processes:  1 active
```

### JSON
```json
{
  "workspace": "/home/user/project",
  "cwd": "src/builtins",
  "policy": {"path": ".tsh-policy.toml", "loaded": true},
  "output_mode": "text",
  "command_count": 42,
  "vcs": {"commits": 3, "head": 3},
  "todo": {"todo": 2, "doing": 1, "done": 5},
  "active_processes": 1
}
```

### XML
```xml
<result>
  <workspace>/home/user/project</workspace>
  <cwd>src/builtins</cwd>
  <policy path=".tsh-policy.toml" loaded="true"/>
  <output_mode>text</output_mode>
  <command_count>42</command_count>
  <vcs commits="3" head="3"/>
  <todo todo="2" doing="1" done="5"/>
  <active_processes>1</active_processes>
</result>
```

## Examples

```bash
inspect
inspect --json
```

## Implementation Notes

- 现有实现在 `src/builtins.rs`，迁移至 `src/builtins/info.rs`
- 需要访问: Shell 状态、CapabilityPolicy、VCS config、todo store、job manager
- 随新功能增加逐步扩展输出字段
