# `spawn` — 异步启动外部命令

## Synopsis

```
spawn <program:String> [args:String...] [flags]
```

## Description

异步启动外部命令，立即返回 job id，不阻塞 shell。使用 `jobs` 查看状态，`wait` 获取结果，`kill` 终止进程。

适合长时间运行的任务（如 `cargo build`、测试套件），AI Agent 可以在等待期间做其他工作。

## Arguments

| Name | Type | Required | Description |
|---|---|---|---|
| `program` | String | yes | 程序名或路径 |
| `args` | String... | no | 程序参数 |

## Flags

| Short | Long | Type | Default | Description |
|---|---|---|---|---|
| | `--timeout` | Duration | 5m | 超时时间（超时后自动 kill） |
| | `--env` | String | | 额外环境变量，`KEY=VAL`，可重复 |
| | `--cwd` | Path | . | 工作目录 |
| | `--tag` | String | | 给 job 一个可读标签，便于 `jobs` 查看 |

## Output

### Text
```
spawned job #1 (pid 12345): cargo build [tag: build]
```

### JSON
```json
{"job_id": 1, "pid": 12345, "program": "cargo", "args": ["build"], "tag": "build"}
```

### XML
```xml
<result>
  <job id="1" pid="12345" program="cargo" tag="build">
    <args>build</args>
  </job>
</result>
```

## Examples

```bash
spawn cargo build --tag build
spawn cargo test --timeout 10m --tag test
spawn python long_script.py --env DEBUG=1
```

## Implementation Notes

- Phase 11.1 新增命令
- 实现在 `src/builtins/process.rs`
- 后台进程注册到 `JobManager`（`src/job_manager.rs`）
- stdout/stderr 异步收集到内存缓冲（受 `max_output_size` 限制）
- 达到 `max_concurrent` (8) 上限时拒绝新 spawn
- 策略检查同 `run`
