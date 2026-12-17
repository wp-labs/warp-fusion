# 基础配置

## 运行模式

```toml
mode = "batch"   # batch（批处理） | daemon（常驻服务）
```

| 模式 | 说明 |
|------|------|
| `batch` | 文件源回放完成后自动退出 |
| `daemon` | TCP 源持续监听，等待信号退出 |

## Runtime

```toml
[runtime]
rule_shards = 1             # 规则并行分片数（1 = 不分片）
rule_exec_timeout = "30s"   # 单条规则最大执行时间
schemas = "schemas/*.wfs"   # schema 文件 glob
rules   = "rules/*.wfl"     # 规则文件 glob
sinks   = "sinks"            # sink 配置目录
```

| 字段 | 类型 | 说明 |
|------|------|------|
| `rule_shards` | int | 单条规则的并行分片数（默认 `1`；别名 `rule_parallelism`；旧 `executor_parallelism` 已废弃，配置时会告警并忽略） |
| `rule_exec_timeout` | duration | 单条规则最大执行时间，超时返回错误 |
| `schemas` | glob | `.wfs` 文件匹配模式 |
| `rules` | glob | `.wfl` 文件匹配模式 |
| `sinks` | path | sink 配置目录 |

### 运行期阈值（dynamic thresholds）

规则里的阈值可以来自外部服务（Redis 等），用 `external()` 取值、运营在页面改数字：

```wfl
rule host_disk_busy {
    events { s : metrics_events }
    let th = to_int(external("wf_rule_threshold", "host_disk_busy:WARNING"))
    match<s.host:5m:fixed> {
        on event { s.busy_percent | avg >= th; }
    } -> score(70.0)
}
```

约定：

- 动态阈值**必须经规则级 `let` 绑定**，阈值位置不支持内联 `external()`（报错会给改法）；
- 阈值在启动时取一次，**判定热路径不访问外部服务**；取不到值即启动失败；
- 与 `resolve` 正交：同一条规则可同时用外置触发线（`>= th`）与外置恢复线（`< lo`）；
- daemon 模式配置 `thresholds_refresh` 后，后台按周期异步刷新外部阈值，修改后一个周期内
  生效（含 `hysteresis` 派生恢复线），无需重启进程；刷新失败或返回非法值时保留上次有效值；
  `batch` / `replay` 或使用 `thresholds_snapshot` 时不启动后台刷新，保证回放可复现。

```toml
[runtime]
# 可选：daemon 后台阈值刷新周期（默认不启动定时刷新）
thresholds_refresh = "30s"
# 用固定值回放：{"<service>|<arg>": 数值}；文件缺 key 直接启动失败
thresholds_snapshot = "run.thresholds.json"
```

```bash
wfusion batch --config conf/ --threshold-snapshot run.thresholds.json
```

快照键 = `service` + `|` + args（与规则里的 `external("service", "arg")` 一一对应）：

```json
{ "wf_rule_threshold|host_disk_busy:WARNING": 82 }
```

## 规则目录的 `_global.wfl`

当 `[runtime].rules` 指向一组 `.wfl` 文件时，运行时会在规则目录下约定查找
`_global.wfl`。如果文件存在，它会作为项目级 WFL prelude 先加载，用来定义所有规则都
可以复用的 `yield preset`：

```toml
[runtime]
rules = "../../models/wfl/*.wfl"
```

对应目录：

```text
models/wfl/
├── _global.wfl
├── 01_scan_detect.wfl
└── 02_traffic_spike.wfl
```

`_global.wfl` 示例：

```wfl
yield preset base_alerts (
    rule_name = @__wfu_rule_name
)
```

普通规则引用：

```wfl
yield scan_alerts : base_alerts (
    sip = e.sip,
    alert_type = "scanner"
)
```

注意：

- `_global.wfl` 只用于声明 `yield preset`，不作为普通规则编译。
- `*.wfl` 可以匹配到 `_global.wfl`，运行时会自动排除它的普通规则编译结果。
- 一个规则可以引用多个 preset：`yield out : base, severity (...)`；后引用的 preset
  会覆盖先引用 preset 中的同名字段，普通 `yield (...)` 中的显式字段最后合并。
- `_global.wfl` 和普通规则文件中不能定义同名 `yield preset`。
- 如果规则目录只有 `_global.wfl`，运行时返回 0 条规则。

### 参数化 yield preset 设计草案

> 状态：设计草案，当前版本尚未实现。

后续可以扩展 `yield preset` 支持调用方传入参数，便于在 `_global.wfl` 中保留公共输出结构，
同时由每条规则传入 `severity`、`source` 等差异化值：

```wfl
yield preset base_alerts <
    severity,
    source = "wfusion"
> (
    rule_name = @__wfu_rule_name,
    severity = $severity,
    source = $source
)
```

引用方式：

```wfl
yield security_alerts : base_alerts<"high"> (
    entity_id = e.sip
)
```

约定：

- `<...>` 是 preset 的参数列表，`(...)` 仍是输出字段 body。
- 无默认值参数必填，带默认值参数可省略。
- preset body 内通过 `$severity`、`$source` 引用参数。
- 参数展开后继续沿用现有 preset 合并和显式字段覆盖规则。

完整语法和诊断约定见 `docs/useage/rules.md` 的“参数化 yield preset 设计草案”。
