# `todo` — 任务管理

## Synopsis

```
todo <subcommand> [args...] [flags]
```

## Description

极简任务管理命令，帮助 AI Agent 记录"下一阶段要做什么"。通过子命令完成全部操作。

状态机：`todo` → `doing` → `done`（三态）。

数据存储在 `.tsh/todo.json`。

## 子命令

### `todo add`

```
todo add <title:String> [flags]
```

新增任务，返回分配的 id。

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--prio` | Enum(low,med,high) | med | 优先级 |
| | `--next` | Bool | false | 标记为下一步任务 |

### `todo list`

```
todo list [flags]
```

列出任务。

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--status` | Enum(todo,doing,done,all) | all | 按状态过滤 |
| | `--limit` | Int | 无 | 最多显示条数 |

### `todo do`

```
todo do <id:Int>
```

将任务标记为 `doing`。

### `todo done`

```
todo done <id:Int>
```

将任务标记为 `done`，记录完成时间。

### `todo edit`

```
todo edit <id:Int> [flags]
```

修改任务属性。

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--title` | String | | 新标题 |
| | `--prio` | Enum(low,med,high) | | 新优先级 |

### `todo rm`

```
todo rm <id:Int>
```

删除任务。

### `todo next`

```
todo next
```

返回建议的下一步任务。优先返回 `doing` 状态的任务，否则返回最高优先级的 `todo` 状态任务。

### `todo clear`

```
todo clear --done
```

清理所有已完成任务。

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--done` | Bool | **必须** | 确认清理已完成任务 |

## Output

### Text (list)
```
[doing] #2 (med) 补充 grep 参数表
[todo ] #3 (high) 设计 todo 命令
[done ] #1 (high) 实现 parser 的转义序列
```

### Text (add)
```
added #4: 实现 VCS 模块 (med)
```

### Text (next)
```
next: #2 (med) 补充 grep 参数表 [doing]
```

### JSON (list)
```json
{"items": [{"id": 2, "status": "doing", "priority": "med", "title": "补充 grep 参数表"}]}
```

### JSON (add)
```json
{"id": 4, "title": "实现 VCS 模块", "priority": "med", "status": "todo"}
```

### XML (list)
```xml
<result schema_version="1">
  <items>
    <item id="2" status="doing" priority="med">
      <title>补充 grep 参数表</title>
    </item>
  </items>
</result>
```

## 存储格式

`./tsh/todo.json`：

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
    }
  ]
}
```

## Examples

```bash
todo add "实现 parser 的转义序列" --prio high
todo list --status todo
todo do 3
todo done 3
todo edit 3 --title "实现 parser 转义 + 单测"
todo rm 7
todo next
todo clear --done
todo list --json
```

## Implementation Notes

- Phase 10 新增命令
- 实现在 `src/builtins/todo.rs`
- 存储逻辑在 `src/todo_store.rs`
- 策略系统：仅允许在工作区内访问 `.tsh/todo.json`
- 与 `inspect` 集成：显示 todo 统计
