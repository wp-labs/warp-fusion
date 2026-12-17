# Sink 配置

## 概述

Sink 配置放在 `sinks/` 目录下，wfusion.toml 中通过 `sinks = "sinks"` 指定路径。

```
sinks/
├── infra.d/           # 基础设施 sink
│   ├── default.toml   #   兜底路由
│   ├── error.toml     #   错误兜底
│   └── monitor.toml   #   监控指标（可选）
├── business.d/        # 业务路由 sink
│   └── alerts.toml
├── connectors/        # connector 定义
│   └── sink.d/
│       └── 01-file.toml
└── defaults.toml      # 全局默认值
```

## 业务路由

规则 `yield` 的 `target_window` 匹配 `windows` 列表，命中则走该组 sink。

```toml
# sinks/business.d/alerts.toml
version = "1.0"

[sink_group]
name = "alerts"
windows = ["network_alerts", "security_alerts"]

[[sink_group.sinks]]
connect = "file_json"
name = "alerts_out"
[sink_group.sinks.params]
file = "alerts.ndjson"
```

| 字段 | 说明 |
|------|------|
| `windows` | 匹配的 window 名列表，`["*"]` 匹配所有 |
| `connect` | 引用 `connectors/sink.d/` 中的 connector 名 |
| `name` | sink 实例名 |
| `params` | connector 特定参数 |

## 文件 sink 滚动与归档

`kind = "file"` 的 sink 可以按容量滚动、限制历史文件个数，并把历史文件压缩归档。
仅支持文本协议（`protocol = "txt"`，默认值；内置的 `file_json_sink` /
`file_proto_sink` / `file_proto_text_sink` / `file_kv_sink` / `file_raw_sink`
都属于这一类）。

```toml
# sinks/connectors/sink.d/01-file.toml
[[connectors]]
id = "file_rolling"
type = "file"
allow_override = ["base", "file", "max_size", "max_rolls", "roll_compress"]

[connectors.params]
base = "./data/out_dat"
file = "alerts.ndjson"
fmt = "json"
max_size = "10MB"
max_rolls = 3
roll_compress = "gzip"
```

| 参数 | 说明 | 默认 |
|------|------|------|
| `max_size` | 单文件容量上限；支持 `10MB` / `512k` / `1GiB` 这类写法（也接受整数字节数），`0` 表示不限制 | `0`（不滚动） |
| `max_rolls` | 保留的历史文件个数，上限 `1024`；`0` 表示滚动时直接丢弃旧文件 | `3` |
| `roll_compress` | 历史文件压缩格式：`none` / `gzip` / `zip`（`true` 等价 `gzip`） | `none` |

行为：

- 写入前检查容量：本次写入会超过 `max_size` 时，先把当前文件滚动出去，再写入新文件。
- 历史文件按新到旧编号：`alerts.ndjson.1`（最新）、`.2`、…；超出 `max_rolls` 的最旧文件自动删除。
- 开启压缩后归档名为 `alerts.ndjson.1.gz` / `alerts.ndjson.1.zip`；每个归档都是独立完整的压缩流，可单独解压。
- 滚动检查发生在每次落盘之前；如果单个写入批次本身就大于 `max_size`，该文件会先超过上限一次，下一批次写入时再滚动。
- 压缩失败不丢数据：回退为不压缩的 `alerts.ndjson.1` 归档。
- 只支持 `protocol = "txt"`；`protocol = "arrow"` 搭配滚动参数会在启动校验时报错。
- 在 `[sink_group.sinks.params]` 里覆盖这些参数时，connector 的 `allow_override`
  必须包含对应字段（内置 `file_*_sink` 定义已包含 `max_size` / `max_rolls` / `roll_compress`）。

## UDP sink

`kind = "udp"` 由 `wp-core-connectors` 提供，每条记录发送一个独立 UDP datagram（无 framing / TLS / 重连）。
与 `tcp` / `syslog` / `file` 一样，记录元数据 `oml_name` 会追加为 `wp_oml_name` 字段。

```toml
# sinks/connectors/sink.d/10-udp_sink.toml
[[connectors]]
id = "udp_sink"
type = "udp"
allow_override = ["addr", "port", "fmt", "send_buffer_size"]

[connectors.params]
addr = "127.0.0.1"
port = 514
fmt = "raw"
send_buffer_size = 65536
```

| 参数 | 说明 | 默认 |
|------|------|------|
| `addr` | 目标地址，支持 IPv4/IPv6 字面量与域名（内置 `udp_sink` 默认 `127.0.0.1`） | 必填 |
| `port` | 目标端口，合法范围 `1..=65535` | `514` |
| `fmt` | 输出格式：`raw` / `json` / `csv` / `show` / `kv` / `proto` / `proto-text` | `raw` |
| `send_buffer_size` | 发送缓冲区字节数，合法范围 `1..=64MiB`（尽力设置，平台拒绝时告警） | `65536` |

## TCP/TLS sink 连接寿命

`kind = "tcp"` 的文本协议支持 `max_connection_age_secs`：连接存活超过指定秒数后，
在下一次写入前重建连接（重新读取 `tls.cert` / `tls.key` / `tls.ca`）。TLS sink 未配置时默认
`86400` 秒，纯文本默认关闭；显式写 `0` 表示关闭。`protocol = "arrow"` 不适用该参数。

## 禁用 wfusion 元字段输出

规则告警输出会附带 wfusion 管理的元字段，字段名前缀为 `__wfu_`，例如：

- `__wfu_rule_name`
- `__wfu_score`
- `__wfu_entity_type`
- `__wfu_entity_id`
- `__wfu_origin`
- `__wfu_close_reason`
- `__wfu_fired_at`
- `__wfu_emit_time`
- `__wfu_summary`

如果某个 sink group 不希望输出其中一部分元字段，可以在 `[sink_group]` 中配置
`wf_meta_disable`：

```toml
[sink_group]
name = "alerts"
windows = ["security_alerts"]
wf_meta_disable = ["__wfu_rule_name"]

[[sink_group.sinks]]
connect = "file_json_sink"
name = "alerts_out"
[sink_group.sinks.params]
file = "alerts.ndjson"
```

如果要禁用全部 wfusion 元字段，可以使用 `__wfu_*`：

```toml
[sink_group]
name = "alerts"
windows = ["security_alerts"]
wf_meta_disable = ["__wfu_*"]
```

`wf_meta_disable` 只允许填写 `__wfu_` 前缀的精确字段，或 `__wfu_` 前缀下的 wildmatch
pattern，例如：

```toml
wf_meta_disable = ["__wfu_rule_*", "__wfu_emit_time"]
```

`*`、`*_time` 这类非 `__wfu_` 前缀 pattern 会被拒绝。运行时不会删除业务字段；它会在发送
record 前把匹配的 wfusion 元字段标记为 `Ignore`，由 sink 编码阶段跳过输出。

如果 sink 同时配置了 `fields` 投影，执行顺序是先按 `fields` 投影，再应用
`wf_meta_disable`。（如果同时还配了 `filter`，它在两者之前求值，见
[按记录分流](#按记录分流filter) 一节。）因此：

- `fields` 用于选择要输出哪些字段。
- `wf_meta_disable` 用于在该 sink group 中屏蔽指定 `__wfu_*` 元字段。

## 按记录分流（`filter`）

一条规则只有一个 `yield`，它的 `firing` 与 `resolved` 记录会写进同一个窗口。
如果要把告警和恢复分开发出去（告警进事实表、恢复走通知），不需要再加一条反向
规则，在 sink 上配 `filter` 即可：**同一个窗口的记录，按内容决定去哪个 sink**。

```toml
# sinks/business.d/alert_split.toml
[sink_group]
name = "alert_split"
windows = ["lifecycle_alerts"]

[[sink_group.sinks]]
connect = "file_json"
name = "firing_lane"
filter = "filters/firing.cond"          # 告警事实表

[sink_group.sinks.params]
file = "alerts_firing.ndjson"

[[sink_group.sinks]]
connect = "file_json"
name = "resolved_lane"
filter = "filters/resolved.cond"        # 恢复通知

[sink_group.sinks.params]
file = "alerts_resolved.ndjson"
```

```text
# filters/firing.cond
$__wfu_status == chars(firing)

# filters/resolved.cond
$__wfu_status == chars(resolved)
```

> **前提**：`__wfu_status` 只有写了 `resolve`（告警生命周期）的规则才会产出。规则
> 没启用 `resolve` 时记录里没有这个字段，上面两条 filter 会什么都匹配不到，对应
> sink 会静默为空——按普通字段过滤，或用 `isset($__wfu_status)` 兜底。
> 同一个记录还会带 `__wfu_episode_id` / `__wfu_episode_start`，`resolved` 额外带
> `__wfu_episode_end`，可以直接用于下游归并。

| 字段 | 说明 | 默认 |
|------|------|------|
| `filter` | 过滤表达式文件的路径。相对路径按工作根目录（`wfusion.toml` 所在目录）解析，也支持绝对路径 | 无（不过滤） |
| `filter_expect` | 期望的判定结果。`true` = 匹配才投递；`false` = 不匹配才投递 | `true` |

`filter_expect = false` 适合「一个 sink 兜住其余所有情况」的场景，例如「没有
`__wfu_status` 的普通事件走这里」。

### 表达式

和 warp-parse 共用同一份实现（`wp-sink-filter`），同一个 `.cond` 文件在两个产品上
判定结果一致。

- 比较：`==` `!=` `>` `>=` `<` `<=`，通配 `=*`
- 逻辑：`&&`、`||`、括号
- 存在性：`isset($field)`
- 字面量：`chars(...)`、`symbol(...)`、`int(...)` / `digit(...)`、`float(...)`、
  `bool(...)`、`ip(...)`、`time(...)`

`ip_net(...)` 之类的其它 WPL 数据类型**不支持**，会在加载期报错（与 warp-parse 行为
一致）。`time(...)` 接受 `2026-12-10 09:30:00`、`2026-12-10T09:30:00`、RFC 3339、
RFC 2822 与 CLF（`06/Aug/2019:00:22:10`）。

文件里可以写注释（`warp-fusion >= 0.18.1-alpha`）：以 `#` 或 `//` 开头的**整行**
（允许前导空白）与空行会被忽略，所以 `.cond` 可以自己解释自己：

```text
# 恢复事件单独走这个出口
$__wfu_status == chars(resolved)
```

只剔整行注释：字面量里的 `#` / `//`（`chars(#tag)`、`chars(http://a/b)`）原样保留。
**行内尾注释不支持**——`#` 可能是字面量的一部分，解析器不猜边界；写了会报
`unexpected trailing input`。只有注释、没有表达式的文件算配置错误（启动失败）。

### 求值顺序

```text
规则产出的记录  →  filter  →  fields 投影  →  wf_meta_disable  →  发送
```

`filter` 在**投影之前**求值，所以：

- 可以按 `__wfu_status` / `__wfu_origin` 这类元字段路由，即使该 sink 的 `fields`
  并不输出它们；
- 被 `wf_meta_disable` 屏蔽的字段不会影响判定（与上面的顺序一致，filter 先跑）。

### 失败行为

wfusion 在这件事上选择**启动即失败**，而不是静默降级：

| 情况 | 行为 |
|------|------|
| `filter` 指向的文件不存在 / 为空 / 语法错误 / 为空字符串 | 启动失败，错误信息带 sink 名与解析后的路径 |
| `filter` 配在 `blackhole` / `discard` / `devnull` 这类 payload-blind sink 上 | 启动失败（这类 sink 不物化记录，filter 无从求值） |
| `filter` 配在走原始字符串投递的 sink 上 | 调用期报错，不静默放行 |

理由是：filter 一旦失效而放行全部记录，恢复通知就会混进告警事实表——这是静默错投，
比启动失败更难发现。

过滤后一个批次可能为空，此时不会触碰 sink（不会建出空文件）。

## 基础设施

### Default（兜底）

未匹配任何业务路由的 window 走这里。

```toml
# sinks/infra.d/default.toml
[sink_group]
name = "default_infra"
windows = ["*"]

[[sink_group.sinks]]
connect = "file_json"
name = "default_out"
[sink_group.sinks.params]
file = "default.ndjson"
```

### Error（错误兜底）

发送失败时走这里。

```toml
# sinks/infra.d/error.toml
[sink_group]
name = "error_infra"

[[sink_group.sinks]]
connect = "file_json"
name = "error_out"
[sink_group.sinks.params]
file = "error.ndjson"
```

### Monitor（监控指标）

```toml
# sinks/infra.d/monitor.toml
[sink_group]
name = "monitor_infra"
windows = ["*"]

[[sink_group.sinks]]
connect = "file_json"
name = "monitor_out"
[sink_group.sinks.params]
file = "metrics.ndjson"
```

## Connector 定义

```toml
# sinks/connectors/sink.d/01-file.toml
version = "1.0"

[connector]
name = "file_json"
kind = "file"

[connector.params]
format = "ndjson"
```

| `kind` | 说明 |
|--------|------|
| `file` | 本地文件 |
| `tcp` | TCP 流 |
| `syslog-tcp` / `syslog-udp` | Syslog 协议 |
| `udp` | 纯 UDP datagram |
| `kafka` | Kafka topic |
| `arrow-ipc` | Arrow IPC 流 |
| `blackhole` | 丢弃（调试用） |

## 默认值

```toml
# sinks/defaults.toml
batch_size = 1024
batch_timeout_ms = 1000
```
