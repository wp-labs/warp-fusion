# Changelog

本文件记录 `wfusion` / `wfl` / `wfgen` / `wfadm` 面向使用者的变更。内部实现细节、依赖版本对齐和测试计数不在此展开。

## [0.25.1-alpha] — 2026-12-24

### 变更

- **升级连接器 `wp-connectors v0.27.0 → v0.28.0`**：VictoriaMetrics sink 改为单记录
  单样本通用导出，直接消费 `wp-reactor 2.23.0` 的 `__name__` / `values` 标准指标样本；
  指标类型与 HELP 通过可选 `[[metrics]]` 声明，条件筛选 / 改名 / 样本拆分上移到上游 OML。
  历史 `insert_url` / `flush_interval_secs` 自动兼容映射为 `endpoint` + `api_path` /
  `flush_secs`；配置错误改为告警并禁用该 sink，不再阻塞进程启动。

### 破坏性

- VictoriaMetrics sink 移除旧按 `stage` 硬编码的 WParse/WFusion 分发，以及 `mapping` /
  `match_fields` / `match_name` / `output_name` / `label_aliases` / `time_format` /
  `time_zone` / `time_unit` / `compat` 等参数；`time_field` 只接受非零 Unix 毫秒整数。
  使用这些参数的现有配置需要按 `wp-connectors v0.28.0` 的新通用指标格式迁移。

## [0.25.0-alpha] — 2026-12-21

### 变更

- **引擎升级 `wp-reactor 2.21.0 → 2.23.0`（发布火车）**，同步以下引擎能力：
  - **自监控改为标准样本格式**：monitor 输出统一为 `__name__` / `values` / `ts` /
    `instance`；指标名为 `wf_{stage}_{name}`，同一批次共用 Unix 毫秒 `ts`，`instance`
    为本进程 PID；`label` 按阶段映射为 `rule_name` / `window_name` / `source_name` /
    `result`。采集或诊断脚本若解析旧 `stage` / `name` / `value` / `time` 字段，需要同步调整。
  - 新增缺失时间列与驱逐原因指标：`window.missing_time_total`、
    `evictor.ingest_fallback_evicted_total`、`evictor.stateless_reclaimed_total`；
    `evictor.time_evicted_total` 现仅统计事件时间过期批次。
- **`wfl limits-est` 适配标准样本格式**：读取新版 `metrics.ndjson` 的 `__name__` /
  `values` / `rule_name` 字段，同时继续兼容旧版 `stage` / `name` / `label` / `value` 记录。

### 修复

- **缺失时间列 / 无状态 `over = 0` 消费窗口不再长期顶满内存并刷屏驱逐告警**：同步引擎
  2.22.0 修复——声明了 `time` 列但入窗批次无有效时间戳时，未 pin 且已 ack 的批次超过
  `over` 后按摄入时间兜底回收；`over = 0` 且存在消费者、无 lookback / D4 pin 的窗口
  按 `acked_floor` 静默回收已消费批次。

## [0.24.2-alpha] — 2026-12-18

### 修复

- **恢复 Linux 发行构建**：补齐 `libsasl2` 构建依赖，解决启用 Kafka SSL/SASL 后 Linux
  版本构建失败导致的 `0.24.0-alpha` / `0.24.1-alpha` 未能发布问题；Linux x86_64 / aarch64
  制品与 Docker 镜像恢复正常产出。

## [0.24.1-alpha] — 2026-12-18

### 修复

- **`wfgen stream` 注入场景不再每个 slice 重发全部实体**：`inject` 的 hit / near_miss /
  miss 实体按完整场景时长比例切分到各事件时间 slice（实体 id 保持全局分段、跨 slice
  不重复，事件时间收在 slice 内），持续注入速率回到场景声明值；修复 2h 场景在 10s 内
  被放大成数百万告警的问题。
- **`wfadm init` 生成的 `test_run.sh` 适配当前 `wfgen stream` 参数**：已移除的
  `--rate-sleep` 改为 `--rate`（默认 0 = 使用场景声明速率），修复初始化项目后 TCP
  daemon 联调直接报未知参数的问题。

### 维护

- `docker/default_setting` 同步 `wfadm init` 最新模板（`test_run.sh` 参数与 TCP
  sink/source connector 新字段）。
- `examples/wp-pipeline/*/wparse/conf/wparse.toml` 移除旧 `[admin_api.auth] mode`
  字段，兼容 `wparse 0.42.1` 的严格配置校验。

## [0.24.0-alpha] — 2026-12-17

### 新增

- **内置 UDP sink**：升级 `wp-core-connectors 0.13` 接入 `kind = "udp"`，每条记录发送一个独立
  UDP datagram，支持 `addr` / `port` / `fmt` / `send_buffer_size`；`wfadm init` 会生成
  `udp_sink` 连接器模板，运行期可直接引用。
- **`wfadm self check` / `self update` 支持下载前缀**：新增 `--url-prefix`（或环境变量
  `WFUSION_UPDATES_URL_PREFIX`），同时作用于 manifest 与制品 URL，并将前缀主机加入下载域名
  白名单，便于通过 GitHub 加速站下载更新。

### 变更

- **引擎升级 `wp-reactor 2.20.0 → 2.21.0`（发布火车）**，同步以下引擎能力：
  - 内置 UDP sink 注册与模板支持；
  - TCP/TLS sink 新增 `max_connection_age_secs` 按连接寿命重建连接（TLS 默认 24 小时），
    对端断链后自动退避重连并启用 TCP keepalive。
- **连接器与自更新依赖升级**：`wp-connectors v0.27.0`、`wp-core-connectors 0.13.0`、
  `wp-self-update 0.5.0`：
  - Kafka 连接器默认开启 SSL / SASL，支持 `SASL_SSL` 认证；自定义参数值含 `=` 不再被截断，
    自动建 topic 同样应用认证参数；
  - VictoriaMetrics 指标样本时间戳参数修复为 `timestamp`，回填/补数时间对齐；
  - UDP sink 迁入 `wp-core-connectors` 后配置不变（新增 `fmt` / `send_buffer_size`）。

### 维护

- `docker/default_setting/connectors/sink.d/` 补充 `10-udp_sink.toml` 模板；文档补充 UDP sink、
  TCP/TLS 连接寿命与 Kafka SASL 配置说明。

## [0.23.0-alpha] — 2026-12-17

### 新增

- **管理 API 新增只读规则目录 `GET /admin/v1/rules`**：返回当前运行期生效规则的名称、kind、
  输入/输出窗口、`yield_version`、规则级 `meta { ... }`、`rule_shards` 以及
  `matches_total` / `instances` / `memory_bytes` / `emitted_total` 运行统计摘要；
  沿用 Bearer 鉴权与 `X-Request-Id` 回显，规则热重载成功后立即反映新的规则集合与 `meta`。

### 变更

- **引擎升级 `wp-reactor 2.19.0 → 2.20.0`（发布火车）**，同步以下引擎能力：
  - 规则 `meta { ... }`（如 `description`、`mitre`、`contract_version`）在编译后保留至运行期；
  - 运行期规则目录查询（`RuntimeControlHandle::rules()`），累计统计不随周期指标 drain；
  - `prometheus_listen` 仅作保留字段的启动日志与文档说明。

### 修复

- **管理 API 鉴权改为恒定时间比较**：Bearer token 校验不再按字节提前返回，避免时序侧信道；
  长度不匹配同样走统一的恒定时间路径。
- **管理 API reload 补齐结构化审计日志**：成功、失败、冲突、参数非法、鉴权失败与进行中
  等场景均记录 `request_id` / `reason` / `version` / `result`。
- **明确 `prometheus_listen` / `--metrics-listen` 为保留字段**：启动日志与文档统一说明当前
  不会监听 HTTP `/metrics` 端口，指标通过 `[metrics.monitor]` sink 导出，避免日志误导。

### 维护

- **`wfadm init` 配置模板**：为 `rule_shards` 补充说明注释，确认不会生成已废弃的
  `executor_parallelism`。

## [0.22.0-alpha] — 2026-12-17

### 新增

- **动态阈值支持后台定时刷新**：daemon 模式配置 `[runtime] thresholds_refresh = "30s"` 后，
  规则外部阈值（Redis 等）修改后会在一个刷新周期内自动生效（含 `hysteresis` 派生恢复线），
  无需重启 `wfusion`。刷新失败或返回非法值时保留上次有效阈值；`batch` / `replay` 或使用
  `--threshold-snapshot` 时保持离线确定性，不启动后台刷新；模型热重载后也会增量刷新既有阈值。
- **`wfadm check` 校验 `[runtime]` 配置**：废弃键 `executor_parallelism` 给出迁移告警，
  未知键或非法配置直接报错（对 partial-scope 项目同样可用）。

### 变更

- **引擎升级 `wp-reactor 2.18.0 → 2.19.0`（发布火车）**，同步以下引擎能力：
  - 并行 sink（`parallel` 配置的 TCP / Syslog / Kafka / HTTP 等）为每个消费 worker 建立独立
    连接并发写出，外部 I/O 不再串行在单个锁后面；文件等串行 sink 行为不变；
  - 回看窗口历史（`Inner` / `Anti` join 右窗与 `window.has()` 目标窗）在容量驱逐时保留
    `over` 范围内历史；全局内存压力下强制截断会输出告警与截断指标；
  - `[runtime] executor_parallelism` 废弃并忽略（配置时告警），统一使用 `rule_shards`；
    `[runtime]` 未知键在启动/校验阶段明确报错；示例、模板与文档已同步迁移。

### 修复

- **`baseline_dev` 零方差突增不再静默返回 0**：历史基线 σ≈0 时，偏离当前均值会给出非零
  偏离值，并支持通过 `baseline_history_sigma_floor` 配置分母下界（默认 `1e-9`）。同时支持
  `baseline_dev(entity, metric, value, event_time)` 显式时间表达式，3 参形态按窗口 schema
  声明的时间字段做相位折桶。

## [0.21.0-alpha] — 2026-12-17

### 新增

- **`project_remote` 支持私有仓库认证**：`[project_remote]` 可配置 `username` 与
  `password`（Gitea access token 可作为 password，`token` 为别名）；双仓库模式下
  `models` / `infra` 组可用同名配置逐字段覆盖。公开或本地仓库不配置即可；
  只写一个会报配置错误。
- **凭据可用 `${SEC_*}` 变量注入**：密钥放在受保护的 `.wfusion/sec_key.toml`
  （兼容 `.warp_parse/sec_key.toml`，键名不写 `SEC_` 前缀）。HTTP(S) URL 内嵌的
  `user:token@` 也会被提取并剥离。凭据不会写入 `.git/config`、日志或错误信息；
  未解析的占位符会直接报错，不会把字面量当 token 发送。
- `wfadm init --repo` / `wfadm conf update` 同步支持上述私仓认证与 `${SEC_*}` 展开。

### Changed

- **引擎升级 `wp-reactor 2.17.1 → 2.18.0`（发布火车）**：同步
  `project_remote` 认证所需的配置字段与 sec 字典加载能力。

## [0.20.1-alpha] — 2026-12-12

### 维护

- **引擎同步到 `wp-reactor v2.17.1`，依赖升级到 `wp-model-core 0.10.3` / `wp-arrow 0.4.3` /
  `wp-sink-filter 0.1.2`**：修复新依赖组合下的编译失败（`Value::Time` 支持时区偏移后，
  引擎侧告警时间字面量的构造未适配）。用户可见行为不变。

## [0.20.0-alpha] — 2026-12-11

### Changed

- **引擎依赖同步到 `wp-reactor v2.17.0`**，随之生效：
  - `resolve ... hysteresis 10%` 可以搭配运行期阈值（`let th = to_int(external(...))`），
    恢复线自动是 `th * 0.9`，不用再手写显式 `resolve` 块；
  - 修掉一个会把“迟滞”静默变成“提前恢复”的问题：动态恢复线过去会读到**触发线**的值；
  - `batch` / `wfl replay` 回放 `resolve` 时“有 firing、0 resolved”不再静默：EOS 收尾
    丢弃活动 episode 的日志升到 `info`，并给出排查指引（关闭 ≠ 恢复，是设计行为）。
- 用户文档补齐：`rules.md` 新增「运行期阈值」（写法、允许的表达式面、取不到值即启动
  失败、改阈值需重启、`hysteresis` 用法）；`cli.md` 补 `daemon` / `batch` 子命令与
  `--threshold-snapshot`，并写清验证 `resolve` 时的两个坑（EOS 不产 resolved、回放
  数据需要连续回落桶）。

## [0.19.0-alpha] — 2026-12-10

### Added

- **运行期阈值：`--threshold-snapshot <file>` / `[runtime] thresholds_snapshot`**。
  规则里的阈值可以来自外部服务（`let th = to_int(external(...))`，见 `wp-reactor 2.16.0`），
  这个参数用一份 `{"<service>|<arg>": 数值}` 的 JSON 把全部动态阈值固定住：录制与回放
  看到同一组值，不再依赖当时 Redis 里的数字。文件缺 key 直接启动失败（不做静默回退）。

  ```json
  { "wf_rule_threshold|host_disk_busy:WARNING": 82 }
  ```

  ```bash
  wfusion batch --config conf/ --threshold-snapshot run.thresholds.json
  ```

  路径先按当前工作目录转绝对（不受 `runtime_base_dir` 影响）。daemon / batch 都支持。
- 引擎依赖同步到 `wp-reactor v2.16.0`。

### Notes

- `[runtime] thresholds_refresh` 目前只告警、尚未生效：本版改阈值需重启进程。

## [0.18.1-alpha] — 2026-12-10

### Changed

- **filter 文件可以写注释了**（随 `wp-sink-filter 0.1.1` / `wp-reactor 2.15.1`）：
  `.cond` 里以 `#` 或 `//` 开头的整行（允许前导空白）与空行会被忽略，filter 文件可以
  自解释：

  ```text
  # 恢复事件单走这个出口
  $__wfu_status == chars(resolved)
  ```

  只剔**整行**注释：字面量里的 `#` / `//`（`chars(#tag)`、`chars(http://a/b)`）原样
  保留；行内尾注释仍不支持（`#` 可能是字面量的一部分，不猜边界）。只有注释、没有
  表达式的文件属于配置错误，启动即失败。
- **表达式行带缩进时不再解析失败**，缩进对齐的 `.cond` 可以直接用。
- 引擎依赖同步到 `wp-reactor v2.15.1`。
- 文档 `docs/useage/config/sink.md`：在「按记录分流」里补上注释写法与行内尾注释的限制。

## [0.18.0-alpha] — 2026-12-10

### Added

- **sink 过滤器：把告警和恢复分到不同 sink**。`[[sink_group.sinks]]` 新增
  `filter`（filter 表达式文件路径）与 `filter_expect`（默认 `true`）。一条规则产出的
  `firing` / `resolved` 记录可以在投递层按 `$__wfu_status == chars(firing)` /
  `chars(resolved)` 分别走进告警事实表与恢复通知，不需要专门再配一条「反向规则」。

  ```toml
  [[sink_group.sinks]]
  connect = "file_json"
  name    = "firing_lane"
  filter  = "filters/firing.cond"
  ```

  表达式与 warp-parse 共用同一份实现（`wp-sink-filter`）：`$f <op> <literal>`、
  `&&` / `||` / 括号、`isset`，字面量 `chars` / `symbol` / `int`(`digit`) /
  `float` / `ip` / `bool` / `time`。文档：
  [Sink 配置 §按记录分流](./docs/useage/config/sink.md#按记录分流filter)。

### Changed

- **filter 在 `fields` 投影与 `wf_meta_disable` 之前求值**：被投影裁掉、被
  `wf_meta_disable` 屏蔽的 `__wfu_*` 字段仍然可以参与判定。
- **filter 配置错误 = 启动失败**：文件缺失、为空、语法错误都会让启动直接失败，
  不会静默降级成「投递全部」。唯一例外是走原始字符串投递的 sink，在调用时报错。
- 引擎依赖同步到 `wp-reactor v2.15.0`（新增传递依赖 `wp-sink-filter 0.1.0` /
  `wp-condition 0.1.0` / `orion_exp 0.2.0`，均来自 crates.io）。

## [0.17.1-alpha] — 2026-12-09

### Changed

- 引擎依赖同步到 `wp-reactor v2.14.1`：`wfl explain` 的 resolve / severity 测试与注释修正，
  无行为变化。

## [0.17.0-alpha] — 2026-12-09

### Added

- **`wfl explain` 渲染 `resolve` / `severity`**：现在显示恢复延迟、时钟
  （`event` / `wall`）、发射策略（`emit once` / `emit every`）、迟滞百分比或显式恢复
  条件，以及分档的档位名、全局级别、绑定标签、比较与阈值。未声明这两项的规则输出
  保持不变；彩色 TTY 与管道（非彩色）输出一致。

## [0.16.1-alpha] — 2026-12-09

### Fixed

- **actual 告警解析优先用 `__wfu_*` 系统字段**：规则自身 yield 的 `status` / `severity`
  不会覆盖生命周期字段（避免同名 yield 字段被误读）；补对应用例。

## [0.16.0-alpha] — 2026-12-09

### Added

- **wfgen oracle 支持生命周期 / 值分档字段**：
  - `OracleAlert`（expected）新增 `severity` / `severity_level` / `prev_severity` /
    `alert_event` / `alert_value` / `episode_id`（与 `status` 一起扁平化到 JSON 顶层）；
    未配置 `resolve`/`severity` 的规则保持空值，不改变旧 expected 形状。
  - `ActualAlert` 从 `__wfu_status` / `__wfu_severity` / `__wfu_severity_level` /
    `__wfu_prev_severity` / `__wfu_alert_event` / `__wfu_alert_value` / `__wfu_episode_id`
    解析同样的字段。
  - `wfgen verify` 在 **expected 侧有值**时对拍这些字段，缺失则跳过（旧 expected 文件兼容）；
    `MismatchDetail` 新增 `reason`（`time` / `score` / `status` / `severity` / ...）。
  - 例：`alert_episode` 实测 6/6 一致（3 firing + 3 resolved，含 `episode_id`）。

## [0.15.1-alpha] — 2026-12-09

### Fixed

- **引擎升级 wp-reactor 2.13.0 → 2.13.1**：分档忽略无数据分支（不再用 ±INF / 0 哨兵
  产出假档位）；触发线低于最低档时，fire 行首次进入档位也会发 `escalate`。
- 文档/测试补齐：`wfl-design.md` §12.13 RL12–RL15 与分档边界用例。

## [0.15.0-alpha] — 2026-12-09

### Added

- **引擎升级 wp-reactor 2.12.2 → 2.13.0**：值分档新增 **全局级别** `__wfu_severity_level`
  （`info=0 < warning=1 < critical=2`），跨规则可比；`yield` 可用 `@__wfu_severity_level`。
- 档位名按产品词表校验（`info < warning < critical`）；未知名字报错；规则可只声明子集。
- 档位选择改为「满足的最高全局级别」，与声明顺序无关。

## [0.14.2-alpha] — 2026-12-09

### Fixed

- **引擎升级 wp-reactor 2.12.1 → 2.12.2**：resolved 行现在也会把 episode 峰值注入档位标签，
  `score(<label>)` 在 `fire` / `escalate` / `resolve` 三行都可求值（不再因恢复行求值失败而丢记录）。

## [0.14.1-alpha] — 2026-12-09

### 维护

- **引擎升级 wp-reactor 2.12.0 → 2.12.1**：`emit every` 的值分档逐窗心跳现在报 episode 最高档
  （与“只升不降”一致，避免消费侧误读为降级）。

## [0.14.0-alpha] — 2026-12-09

### Added

- **引擎升级 wp-reactor 2.11.1 → 2.12.0（发布火车）。**
- **WFL 值分档 `severity`（#140 B12）**：同一条告警按指标值分级，升级不换身份：
  ```wfl
  match<host:1m:fixed> {
      on event { cpu: m.cpu | avg >= 80; }
      resolve after 5m hysteresis 10%
      severity warning  when cpu >= 80
      severity critical when cpu >= 90
      emit once
  }
  ```
  - `severity <name> when <label> <cmp> <number>`，按声明顺序从低到高，命中取最高满足档；
  - 需要 `resolve`；当前仅支持事件路径规则（不支持 `on close` / `and close`）；
  - 档位只升不降，升级即使在 `emit once` 下也发一条 `escalate`，共用同一 `__wfu_episode_id`。
- **告警契约新增字段**（仅配置 `severity` 的规则）：`__wfu_severity`、`__wfu_prev_severity`、
  `__wfu_alert_event`（`fire`/`escalate`/`resolve`）、`__wfu_alert_value`（**告警得分**）。
  `yield` 可引用 `@__wfu_severity` / `@__wfu_alert_value` 等。
- `wf-examples/core/severity_tier`：值分档示例（warning → escalate critical → resolved）。

## [0.13.2-alpha] — 2026-12-08

### 维护

- **引擎升级 wp-reactor 2.10.2 → 2.11.1**（发布火车）：
  - **#140 B6/B7：`on event` 同一步支持多谓词 `&&`（区间/AND 触发）**。`wfl` 现在能编译区间型规则：
    ```wfl
    on event { e.cpu | avg >= 80 && e.cpu | avg < 90; }
    resolve after 5m { e.cpu | avg < 80 || e.cpu | avg >= 90; }   // 补（&& → ||）
    // 或 resolve after 5m hysteresis 10%（机械展开为 avg < 72 || avg >= 99）
    ```
    多谓词 `hysteresis` 逐分支翻转阈值并取补；显式 `resolve` 可按位置镜像 `&&`/`||` 补步。
  - **2.10.3：close 形态（`and close`）的 firing 行也带 episode 身份**，与后终 `resolved` 共用同一个 `__wfu_episode_id`。
- **`wfgen` oracle 适配**：`StepPlan` 新增 `combine` 字段，测试用例字面量补 `combine: Default::default()`（行为不变）。

## [0.13.1-alpha] — 2026-12-08

### 修复（`recover` 三轮回看）

- **`recover` 只能用于 `hit`**：`near_miss` / `miss` 写 `recover` 现在解析期报错（它们本就不产生告警，没有 episode 可恢复）；`expect_resolved` 也只在 `hit` 上置位，避免无意义的 INJ3 失败。
- **`recover for <dur>` 必须 ≥ 规则的 `resolve after`**：引擎用的是规则值，场景不能把恢复提前；写短了现在生成期报错（此前会少生成回落窗口、静默不恢复）。
- **拒绝 `resolve ... wall` 的规则**：墙钟恢复不可确定性重放、oracle 无法对拍，`recover` 直接报错。
- **规则无 `resolve after` / 无事件步时提前报错**（此前会静默产出 0 条或错到底）。
- 文档修正：`OracleAlert.status` 会写进 `.except.jsonl`（加性字段），不再声称“既有 expected 形状不变”；EBNF 补 `recover_block`。

### 测试

- 补：`recover` 用于 `near_miss` 拒绝、`for` 短于规则、`for` 长于规则仍能恢复、规则无 `resolve`、`resolve ... wall` 拒绝。

## [0.13.0-alpha] — 2026-12-08

### 新增

- **`.wfg` 场景可以表达「命中 → 静默 → 恢复」（#140 B8）**：`hit` 用例体内新增 `recover [for <dur>] { use(...) x N }`，为**同一实体**在命中窗口之后按 epoch 桶对齐地追加若干**回落窗口**事件。规则声明 `resolve after` 时，引擎会据此到点输出 `resolved`：
  ```wfg
  inject {
      hit<src_ip: 10> for cpu_rule LoginWindow {
          use(cpu=95) x 3
          recover for 10s { use(cpu=50) x 1 }
      }
  }
  ```
  - 回落窗口数 = `ceil(resolve_after / window) + 1`（多出的一个推进水位、收口最后一个窗口）；命中簇压进同一个 epoch 桶，回落事件各占一个连续的后续桶。
  - `for <dur>` 用来要求**更长的静默时长**（必须 ≥ 规则的 `resolve after`，否则引擎来不及恢复、生成期报错）；省略则取规则值。
  - 场景 `duration` 不够容纳整个 episode 时生成期直接报错（给出所需时长）。
- **生成期断言 INJ3**：`recover` 用例的每个 hit 实体必须在 oracle 里产出一条 `status = resolved`；没有则报错（附「值没低于阈值 / duration 太短」的排查提示）。
- **`OracleAlert.status`**：oracle 告警新增 `__wfu_status`（`firing` / `resolved`）字段；旧数据/未知为空串且不序列化。`.except.jsonl` 因此新增一个 `status` 字段（加性，不影响 `verify` 的匹配键）。`wfgen verify` 的 expected 自然带上 `resolved` 行。

### 边界

- `recover` 只能用于 `hit` 用例（`near_miss`/`miss` 解析期报错）；目标规则必须声明 `resolve after`；暂不支持与 `join` 同用。
- 设计说明见 `docs/design/wfg-design.md` §12。

## [0.12.6-alpha] — 2026-12-08

### 修复

- **`resolve` + `and close` / `on close` 的规则重新能恢复**（2.9.0 引入的回归）：这类规则的命中记录由 close 路径产出，而 2.9.0 改成“close 只刷新 episode”后，episode 永远不会被建立 → 永不产出 `resolved`（`__wfu_episode_*` 字段也不出现）。现已修复；注意这类规则的 firing 行仍不带 episode 身份（只有 resolved 带，与 `emit` 不适用于 close 规则的告警一致）。
- **batch 关机排空屏障降级**：某个任务异常导致会合等不到时，不再每轮等满超时（避免关机时长放大）；首次超时后直接降级并打 warn。

### 维护

- **引擎升级 wp-reactor 2.10.1 → 2.10.2**（含上述修复与 review 补测）。

## [0.12.5-alpha] — 2026-12-08

### 修复

- **batch 模式下「规则 → 中间窗 → 规则」链路不再静默 0 行**（warp-fusion#140 B11）：`wfusion batch` 回放结束时同时 cancel 所有 rule task，下游规则可能在上游把中间行写进目标窗口之前就退出，导致建立在中问窗（`*_enriched_feed`）上的告警在 batch 里一条也不出（daemon 正常）。现改为按**中间窗链路最长跳数**多轮排空，每轮处理输入 + 冲刷中间窗后再会合；daemon 行为不变。CI / 本地回归现在可以直接用 `wfusion batch` 验证中间窗链路。
- 回归用例：`wf-examples/core/intermediate_window`（batch 与 daemon 断言行数一致）。

### 维护

- **引擎升级 wp-reactor 2.10.0 → 2.10.1**。

## [0.12.4-alpha] — 2026-12-08

### 新增

- **WFL 新增 `resolve after <dur> wall`**：恢复时长改用**处理墙钟**度量（默认仍是事件时间）。用于“指标回落之后实体停报、不再有事件推进事件时间”的场景——这种情况下事件时间规则永远不会恢复，而 `wall` 能到点恢复；“从未观察到回落就停报”仍然不会报恢复。可叠加 `hysteresis`：
  ```wfl
  resolve after 5m hysteresis 10% wall
  ```
- **`wfl` 校验提示**：`wall` 时钟的规则不可确定性重放（checker warning），不应进 `wfgen` oracle 对拍。

### 修复

- **声明 `resolve` 的规则不再走列式直写发射**：该路径不写 `__wfu_*` 生命周期列，会让 firing 记录丢掉 episode 身份。现整体回落行式发射（与 close 侧同口径）。

### 维护

- **引擎升级 wp-reactor 2.9.0 → 2.10.0**：带入 `resolve ... wall` 与上述发射路径修正。不写 `wall` 的规则行为不变。

## [0.12.3-alpha] — 2026-12-08

### 新增

- **WFL 新增 `emit once | emit every`（写在 `resolve` 之后）**：默认 `emit once` —— 一条告警（episode）只发一条 firing，稳态下不再每窗口刷一条记录；需要逐窗心跳的规则写 `emit every`。告警的“开始 / 结束”各一条，重复通知（`repeat_interval`）交由消息中心按策略决定。
- **firing 记录也带告警身份**：声明了 `resolve` 的规则，firing 与 resolved 共用同一个 `__wfu_status` / `__wfu_episode_id` / `__wfu_episode_start_time`（`__wfu_episode_end_time` 只给 resolved，不猜 `endsAt`）。消费侧可以直接按 `episode_id` 把恢复配回对应的告警，不再靠 `(rule, entity)` 推断；引擎重启、`emit every` 的重复 firing、重投乱序都不会配错。未声明 `resolve` 的规则输出不变。
- **`wfl` 内联测试 DSL**：`@__wfu_status` 在 firing 行上求值为 `"firing"`（此前为空串）。

### 维护

- **引擎升级 wp-reactor 2.8.1 → 2.9.0**：带入 `emit once/every`、episode 在首个命中时建立、firing 带 episode 身份。未声明 `resolve` 的规则输出逐字节不变。

## [0.12.2-alpha] — 2026-12-08

### 修复

- **停机 / EOS 收尾不再合成恢复（`resolved`）事件**：此前收尾路径会把仍在 firing 的告警逐条输出一条 resolved，结果是「关闭」被当成「恢复」——消费侧会收到假通知。现改为收尾只丢弃 open episode，不产生任何输出；正常工作流里的恢复（窗口完整到期、连续回落满 `after`）不受影响。恢复通知在无数据/停报场景下统一由消费侧看门狗兜底。
- **`wfusion check` / 内联测试 DSL 同步**：`.wfl` 里的 `close_trigger` 收尾同样不再伪造 resolved——要断言恢复，请继续 `tick` 推进水位，让窗口自然收口。

### 维护

- **引擎升级 wp-reactor 2.8.0 → 2.8.1**：带入上述收尾语义修正（`CepStateMachine::drain_resolved_episodes` 移除，改为 `discard_open_episodes()`）。未写 `resolve` 的规则输出不变。
- **`wfgen` oracle 与引擎对齐**：期望侧 EOS 不再补 resolved，避免与 `wfusion batch` 对拍时误报差异。

## [0.12.1-alpha] — 2026-12-08

### 修复

- **`wfgen` oracle 收尾补齐告警生命周期 `resolved`**：`wfgen gen` 计算期望告警时复用真实引擎，但 EOS 收尾此前只做 `close_all`，遗漏了运行时的 `drain_resolved_episodes`——导致启用 `resolve` 的规则在“只在收尾时才恢复”的场景下，期望侧少一条 resolved，与 `wfusion batch` 对拍会误报差异。现补上 drain，与运行时 flush 语义一致。

## [0.12.0-alpha] — 2026-12-07

### 新增

- **WFL 新增 `resolve`：告警恢复（生命周期）**。`match` 块内可写 `resolve after <dur> { ... }` 或 `resolve after <dur> hysteresis <pct>%`：指标回落到恢复门槛并**持续满足 `after`** 后，引擎在同一条告警身份上输出一条恢复记录，供告警结束/指标回落时再推一条通知，无需额外配置反向规则，也不会绕开现有降噪与限速。恢复记录携带 `__wfu_status="resolved"`、`__wfu_episode_id`（16 hex）、`__wfu_episode_start_time`、`__wfu_episode_end_time`；普通告警记录保持原有字段集，`yield` 中可用 `@__wfu_status` / `@__wfu_episode_*`。当前仅支持 `:fixed` 窗口的单 stage `match` 规则，且与 `on event<accu>`、`conv`、管道 stage 互斥。
- **新指标 `alert.resolved_total` / `alert.episodes_dropped_total`**：恢复事件发射数，以及因容量上限被拒收的告警生命周期实例数（分片规则按规矩求和）。

### 维护

- **引擎升级 wp-reactor 2.7.0 → 2.8.0**：带入上述告警生命周期能力与指标；未写 `resolve` 的规则输出与 2.7.0 逐字节一致。告警生命周期实例上限同步改为合规跨分片总量（此前每分片各占一份）。

> 本次仅引擎侧产出恢复事件；恢复通知的消费、路由与幂等将由消息中心侧接入。

## [0.11.1-alpha] — 2026-11-15

### 维护

- **引擎升级 wp-reactor 2.6.1 → 2.7.0（CEP 实例内存大幅下降）**：实例内每个被引用字段原本都建一条 1024 条上限的值序列——包拑 `s.http_url` 这类只读末值的普通投影、`first(b.body)` 这类只要首值的引用。现按用途分类存储，普通投影 / `last` / `first` 只占 1 个槽，仅 `collect_*` / `stddev` / `percentile` 等真正需要历史的函数保留有界序列；同时字段序列与 L3 收集值新增 64 KiB 字节上限。线上规则实测单实例 59.4 KB，预估降至 8–12 KB 量级，语义不变（裁剪后首值仍被钉扎）。
- **新增指标 `rule.instances_rejected_total`**：被 `limits.max_instances` / `limits.max_memory` 拒收的新 key 累计数。此前上限生效后是静默丢检测，无任何信号可告警。
- **`rule.memory_bytes` 恒有值**：不再需要为规则配 `limits.max_memory` 才会记账；依赖「未配 limits 时该指标为 0」做判定的告警 / 看板需相应调整。

## [0.11.0-alpha] — 2026-11-05

### 新增

- **文件 sink 支持容量滚动与历史归档压缩**（warp-fusion#127）：connector 新增三个参数——`max_size`（单文件字节上限，支持 `10MB` / `1GiB` 写法，`0` 表示不滚动）、`max_rolls`（保留的历史文件个数，默认 `3`）、`roll_compress`（`none` / `gzip` / `zip`，默认 `none`）。达到上限时先滚动再写，历史文件依次为 `out.dat.1` / `.2` / …，最旧的超出保留个数后自动删除；开启压缩后归档名为 `out.dat.1.gz` / `out.dat.1.zip`，每个归档可独立解压。仅支持文本协议（`protocol = "txt"`）。配置说明见 [`docs/useage/config/sink.md`](docs/useage/config/sink.md)。

### 连接器

- `wp-core-connectors` 0.10 → 0.11（引擎 wp-reactor 2.6.0 → 2.6.1）：带入文件 sink 滚动/归档能力，并升级 `zip` 9.x / `zstd` 0.14（修复对应 RUSTSEC 公告）。内置 `file_*_sink` 定义的 `allow_override` 增加 `max_size` / `max_rolls` / `roll_compress`。

## [0.10.1-alpha] — 2026-10-13

### 维护

- 内部代码风格清理（`wfgen` 一处 clippy 告警）；无行为变化。

## [0.10.0-alpha] — 2026-10-13

### 新增

- **WFL 新增 `to_int(x)`**：把数字字符串字段（如 `"6"`、`"1036"`）转成整数，可直接用于数值比较（`to_int(s.count) >= 3`），无需再用 `regex_match` 模拟数值范围；空串 / 非数字 / 非整值（`"6.5"`）/ 缺失得到 null（条件不成立）。

### 修复

- **WFL `case` 的 subject 缺失或为 `null` 时改走 `_` 默认分支**：`case e.severity { "high" => "HIGH", ..., _ => "UNKNOWN" }` 在 severity 字段缺失或为 null 时得到 `"UNKNOWN"`，而非空值；未写 `_` 时仍得 null。

### 引擎（对齐 wp-reactor 2.6.0）

- 引擎对齐 wp-reactor 2.5.1 → 2.6.0：带入上述 WFL `to_int` 与 `case` null 语义修复。无其他源码改动。

## [0.9.0-alpha] — 2026-10-12

### 引擎（对齐 wp-reactor 2.5.1）

- 引擎对齐 wp-reactor 2.4.0 → 2.5.1；整条依赖链升级到 **orion-error 0.9**（`orion-variate` 0.14 / `orion_conf` 0.8），并同步连接器依赖到 0.9 世代：`wp-connector-api` 0.14、`wp-connector-utils` 0.5、`wp-core-connectors` 0.10.1、`wp-connectors` v0.23.1、`wf-connector-api` 0.4、`wp-self-update` 0.4、`wp-knowledge` 0.19。
- 目的：依赖图中不再同时出现 orion-error 0.8 与 0.9 两个互不互通的 `StructError`。无源码改动，行为不变。

## [0.8.0-alpha] — 2026-10-12

### 新增

- **monitor 指标可按配置筛选 `[metrics.monitor]`**（warp-fusion#115）：可按 `stage` / `name`（指标名）/ `target`（标签）的通配规则选择哪些运行指标发往 monitor sink（文件 NDJSON、VM 等），支持 `include` / `exclude`（`exclude` 优先）与 `default = "include" | "exclude"`。未配置时行为不变；详见 [`docs/useage/config/metrics.md`](docs/useage/config/metrics.md)。

### 引擎（对齐 wp-reactor 2.4.0）

- 引擎对齐 wp-reactor 2.3.0 → 2.4.0：新增 monitor 指标筛选（`[metrics.monitor]`）；被排除的指标不再写入 monitor sink，仅 monitor 读的指标族启动期即不采集。

## [0.7.0]

`.wfg` 注入语法重写（**破坏性**，现有场景需改写）：旧写法在加载期报错并给出改写方向，语法用法见
[`docs/useage/scenarios.md`](docs/useage/scenarios.md)、旧写法逐条对照见
[`docs/design/wfg-design.md`](docs/design/wfg-design.md) §5。引擎对齐 wp-reactor 2.3.0、连接器对齐 wp-connectors 0.21.0。

### 新增

- **生成期硬断言 INJ1 / INJ2**：`hit` 的每个实体必须报警、`near_miss` / `miss` 的每个实体必须不报警，失败点名实体。
- **跨流注入 `join <window> as <key> { … }`**：为规则的 join 目标窗造配对事件（支持 snapshot 与 join-then-key 形态）。
- **背景实体分布 `entity <window>.<field> zipf(…)`**：背景按 Zipf 权重从实体池抽取并保留新实体比例，值域与注入实体分区。
- **`replay <window> { use from "file" }`**：把现成数据原样灌进去（不写条数、不做实体数学、不参与断言）。
- `use(...)` 可以写结构化值（object / array / `null`，含多层嵌套），规则里可以用 `s.source_finding_obj.title` 这类嵌套路径读。
- `without(preds) [within D]`：声明「该实体的窗口内不得出现匹配事件」。
- `on each` 规则可作注入目标；数量显式写（总条数 = 背景配额 + 注入）。

校验期新增 13 个错误码（VN22–VN35，触发条件见 [`docs/design/wfg-design.md`](docs/design/wfg-design.md) §4.1）。

### 修复

- `wfgen verify` 不再把「空对空」算成通过（两侧都是 0 条时此前报 `pass`）——要接受空输入用 `--allow-empty`（`wfl verify` 同名旗标）。
- `--no-expect` 不再静默关掉注入断言，并清掉上一次遗留的期望文件（陈旧期望会让对拍拿旧期望比新数据）。
- `use(...)` / `without(...)` / join 块里写实体键字段或 schema 时间字段一律拦下（VN12 / VN35）：此前会被静默换成别的值，断言随之指错实体；join 驱动侧的连接键值也不再需要手写 `use(...)` 去凑。
- 对拍口径修正：`digit` 按列类型取值（>2^53 的 ID 此前被量化成另一个数）；链式规则的中间管道输出不再当最终告警写进期望；`stats` 收口口径对齐引擎。
- 背景不再与注入实体的键值撞车（负样本的「必不报警」此前可能被背景噪声破坏）。
- `use from "file"` 现在真正生效（此前文件里的值用不上）。
- 场景注解只认 `duration` / `seed`（其他键此前被静默忽略）；`wave` / `burst` / `timeline` 此前按常量速率生成（压测强度静默失效）。
- `.wfg` 的 `lint` 不再 panic；join 块里的 `use from` 会被解析；同一窗口重复声明 `stream` 会被拦下。
- `wfgen lint` 现在也检查规则语义（此前只看 `.wfg` 结构，会出现「`lint` 说 OK、`gen` 才报错」；阈值非常量这类能过编译、运行期却永不触发的写法现在 `lint` 就会报出）。
- `close` 规则尾部实例的时间此前可能与引擎对不上；`array/<base>` 此前丢失数组结构与值。
- `wfgen verify` 的对拍匹配显著提速；`wfgen dump-frames` 不再需要一个在跑的 daemon。
- admin API 的超限请求体稳定返回 413（此前偶发连接被重置）。

### 命名

“oracle”向用户侧统一改叫**期望**（标识符不动）：`--no-oracle` → `--no-expect`；`verify` 报告字段 `oracle_total` → `expected_total`、`schema` 升到 `/v2`；文档改名 `docs/EXPECTATION_VERIFY.md`。

### 引擎（对齐 wp-reactor 2.3.0）

- 新增在线行为基线检测（`judge` / `detect`）与 `baseline_dev` / `sumsq` / `phase_bucket` 内建；外部供给刷新一致性提升、供给 SQL 变量配置错误改为启动即报错。
- 规则里「能编译、但永远不生效」的写法改编译期报错（位置不对的集合 / 统计函数与 `window.has` / `baseline`、无限定 `has(...)`、`stats` 桶键写成表达式）。
- `|v| >= 2^53` 的大整数不再被量化；修掉几处静默丢数据的输入路径（`arrow_framed` 文件源丢批、接收侧不支持的列组合让投影作废）。

## [0.6.3]

### 修复

- **`first(field)` 超过字段历史上限后漂移（issue #100）**：窗口内超过 1024 条事件后最早样本被丢弃，用它组成聚合唯一键或 `alert_id` 会输出多个唯一键；现固定为实例内最早事件的值（样本上界 1024→1025，`collect_*` / `min` / `max` / `sum` / `avg(alias.field)` 会包含最早样本）。
- **阈值表达式必须是编译期常量（issue #101）**：字段引用、非常量 `let`、函数调用（`first` / `collect_*` / `now*` / `baseline` 等）此前能通过编译，但运行期该分支永不触发且无报错；现编译期拒绝。

### 语言

- 规则级**常量** `let`（如 `let THRESHOLD = 3`）可直接作阈值；非常量 `let` 仍拒绝，pipeline stage 内不可引用规则级 `let`，`let` 重名报错。
- 超复杂输入改为编译期报错（此前是编译进程栈溢出 abort）：表达式嵌套分组 ≤ 5 层、同一分组内算子链 ≤ 16 层、规则级 `let` 引用链 ≤ 5 层；`let` 前向引用改为明确的声明顺序错误。

### 引擎

- 对齐 wp-reactor v2.0.24。

## [0.6.2]

### 修复

- **L3 序列函数只写在规则级 `let` 中时输出为空（issue #99）**：`first` / `last` / `collect_*` 等只出现在 `let` 里（yield 以 let 名间接引用）时结果为空（entity 输出 `alert_id` 为空）；现已修复，与直接写在 `yield` 中一致。

### 引擎

- 对齐 wp-reactor v2.0.23：含异步落盘 flush 竞态修复与 `@first_match_time` 语义文档/覆盖（公开 API 与规则语义不变）。

## [0.6.1]

### 修复

- **Kafka NDJSON 数字时间戳不再转 null（issue #95）**：NDJSON→Arrow 解码支持 JSON 数字时间戳（秒/毫秒/微秒/纳秒按位宽归一化）、数字字符串与 `%Y-%m-%d %H:%M:%S`——Kafka 与文件输入的时间字段一致；布尔文本（`1/0`、大小写、空白）同步对齐（wp-connector-utils 0.2.1）。

### 变更

- **工程内务**：移除 `wfusion` CLI 遗留的 moju 建模注解及其依赖（公开行为不变）；依赖树常规升级（arrow 59.3 等）。

## [0.6.0]

### 变更

- **alpha → beta 通道提升**：内容等同 alpha v0.5.10——`events` 条件复用规则级字符串字面量 `let` 正则（issue #90）、对齐 wp-reactor v2.0.21 与 wp-connectors v0.20.0；版本线进入 0.6.x。

## [0.5.10]

### 语言（对齐 wp-reactor 2.0.21）

- **`events` 条件支持复用规则级字符串字面量 `let` 正则（issue #90）**：同一正则可在多个字段（如 URI/请求头/请求体）的 `regex_match` 中按名引用，`let` 可置于 `events` 之前或之后；语义与内联一致，非法/未定义引用静态报错。

### 引擎

- 对齐 wp-reactor v2.0.21（其余为内部重构，公开 API 与规则语义不变）；`wp-connectors` 对齐 v0.20.0。

## [0.5.9]

### 修复

- **TCP 连接修复**：`wp-core-connectors` 0.8.3 → 0.8.4——修复 TCP 连接回归（socket2 回退 0.6.x → 0.5.10）。规则语言与公开 API 不变。

## [0.5.8]

### 引擎（对齐 wp-reactor 2.0.19）

- 对齐 wp-reactor v2.0.19：内存驱逐 WARN 防刷屏（issue #86）——驱逐告警改为首条详报 + 滚动/收尾汇总，不再每条驱逐刷屏；拒收/抖动计数保留供指标告警。其余为内部工程重构（公开 API 与规则语义不变）。

## [0.5.7]

### 引擎（对齐 wp-reactor 2.0.18）

- 对齐 wp-reactor v2.0.18（2.0.16–2.0.18 均为内部工程重构，公开 API 与规则语义不变）。

### wfl

- **L1 结构化回执**：`wfl test --format json`（verify 同构）——断言级通过/失败回执。
- **L2 对抗测试生成**：`wfl test --gen-negatives`——按 bind-guard（`field == literal` / `!= literal`）自动追加违反行反例，断言命中数不变。
- **L3 检测意图编译**：`wfl intent`——`.wfi` 正样本（`hits >= 1`，漏报）/负样本（`hits == 0`，误报）编译回执。
- **`wfl limits-est`**：按 `metrics.ndjson` 实测峰值推荐 `max_memory` / `max_instances` = 峰值 × headroom（默认 2）。

### wfgen

- **L4 性能门禁**：`wfgen perf-diag --gate`，超限即红。

### 示例 / 文档

- 新增 `hello_detection` 集成示例与 memory-limits 指南；`ssh_brute_force` 回放补 `_stream` 字段；README 定位与许可说明更新。

## [0.5.6]

### 语言（WFL，对齐 wp-reactor 2.0.15）

- **match 分组 key 支持函数/字面量派生表达式（issue #80）**：`coalesce(s.a, s.b, "unknown")` / `concat` / `case` / 字面量等表达式的求值结果可直接作窗口分组 key（`match<k:10m>`），与普通字段 key 混用；`let` 引用链编译期展开为纯事件表达式。
  - 缺失语义：`coalesce` 将空串视为空值，需非空兜底（如 `"unknown"`）才稳定归组不丢事件；无回退且求值为空时与 key 缺失一致（事件不入组）。
  - 表达式派生 key 支持 `rule_shards` 分片：同派生键事件恒入同分片，跨事件窗口聚合状态完整。
  - 窗口统计/查询类与 `now*` 时间函数不可作 key（checker 编译期报错）。
  - 示例：`examples/rules/match_expr_key_demo`（coalesce 实体归一作分组键）。
- `match_let_demo` 示例补充 let 派生字段作 match key 的写法（issue #83 形态，与直接写字段结果一致）。

### wfl

- **`wfl verify` EOF 收口修正（issue #23）**：对 span 短于窗口的验证数据，`and close` 规则不再等窗口自然过期——EOF 统一 close 剩余实例，verify 与期望命中一致。

### 引擎（对齐 wp-reactor 2.0.15）

- 对齐 wp-reactor v2.0.15（match 表达式派生 key、fanout 表达式分片、异步落盘等待看门狗等）。

## [0.5.5]

### 语言（WFL）

- **`let` 派生字段（issue #79）**：规则内多处输出共享的复杂逻辑一处定义、链式引用（如 `dedup_key` → `alert_id`），`entity` / `yield` / `where` / `score` 均可按裸名引用；支持 match / close / on-each / deferred 路径，stats 规则暂不支持（checker 报错）。
- **`case` 值分派表达式（issue #79）**：`case x { "crit" | "alert" => "CRITICAL", _ => x }` 替代多层 if/else 做枚举归一化（多模式 `|` / 默认 `_` / 短路求值）；关键字用 `case`，`match` 保留给规则级 CEP 子句。
- 示例：`examples/rules/match_let_demo`（let 链式派生 + case 归一化）。

### 引擎（对齐 wp-reactor 2.0.12）

- 对齐 `wp-reactor` v2.0.12：`rule_parallelism` → `rule_shards`（无状态 each 规则整批分片，输出链并行）；`parse_parallelism` / `parse_buffer_bytes` 废弃（引擎忽略）。

### wfgen

- **`verify-nexmark --detail-diff`**：期望字段级明细对拍——每条告警的 yield 字段值与引擎输出逐行比较，验证从计数级提升到字段级。

## [0.5.4]

### 引擎（对齐 wp-reactor 2.0.10）

- 对齐 `wp-reactor` v2.0.10，核心是 join 索引多 key 支持与多规则对拍正确性修复：
  - **join 索引多 key**：多规则在同一窗口按不同 key 字段 join（q8 按 seller / q20 按 id 共窗）时，后注册者原先回退全窗扫描 O(全窗)×pending、混跑冻结；现在每个 key 字段各建索引，`mix` 混跑恢复可用。
  - **多规则正确性**：q8/q11/q6/q7 对拍定位的一组修复（join 索引字段校验 / 分片冲突检测 / stats 键字段注入 / close_all 水位对齐粒度）。
  - **snapshot join**：首批索引竞态 + gate 性能回退修复（q20 回退 10–12%→3.7%）。
  - 关机尾批丢失 + q13 中间管道消费竞态修复。

### 许可

- 许可证明确为 **Elastic License 2.0（ELv2）**：企业内部自用免费（含部署 / 修改 / 嵌入自有产品）；作为托管服务对外提供需商业授权。

## [0.5.3]

### 语言（WFL）

- **顶层列表 + `use` 导入（issue #73）**：`name = ("a", "b", ...)` 一处定义，多规则 `expr in <name>` / `expr not in <name>` 引用；`use "lists.wfl"` include 导入目标文件全部顶层列表（无可见性控制，全部可见）。
  - 编译期展开为字面列表 + **InList 类型检查**（元素-左值类型比对，字面与命名列表统一；混合类型/不兼容报错）。
  - 错误面：未知名 / use 目标缺失 / 循环引用 / 重名 → 报错（lint 与 compile 同一条路径）。
  - `wfl lint`/`test`/`replay`/`explain` 四命令统一走 `load_wfl_with_imports`（use 解析）；`wfl fmt`（tree-sitter 语法）对列表声明的支持待 tree-sitter-wfl 同步更新。

### 引擎（对齐 wp-reactor 2.0.9）

- 对齐 `wp-reactor` v2.0.9（内部引擎修复）。

### wfgen

- **stats 规则接入期望对拍**：q15–q19 verify 一致；期望按绑定窗口喂行 + 中间事件入队。

## [0.5.2]

### 引擎（对齐 wp-reactor 2.0.8）

- 对齐 `wp-reactor` v2.0.8；`mimalloc` 周期回收（`WF_COLLECT_MS`，默认 5s），q18 RSS 显著优化。

## [0.5.1]

### wfusion

- **mimalloc 内存分账**：`mi_process_info` 暴露的进程内存计入 `metrics alloc.*`，可观测真实内存占用。

### wfgen

- **发送缓冲可配**：`WFGEN_SEND_BUF`（默认 1MB）；perf-diag 发送 8KB→1MB（注入 620MB/s→6.9GB/s）。
- **perf-diag 流式发送**：消除整文件读入内存（30M 6.4GB×2 峰值下降）。

## [0.5.0]

### wfgen —— NEXMark 数据生成与期望对拍

- **数据生成对齐 Flink 官方**：`gen-nexmark` 分布参数逐项修正（字符串字段 / extra padding / 固定 100µs 事件速率 / nextExtra 区间 / cold 90% / horizon 毫秒取整）；`bid.url` 对齐官方 `getBaseUrl`（3 段目录，支撑 q22）；`bid` 增 `channel_id` 字段（q21 对齐）。
- **`gen-nexmark --check` 自检**：值域 / 时间戳 / 流计数 + md5 指纹 + 流序自检；`--check` / `verify-nexmark` 输出 Flink NEXMark 符合性声明。
- **`verify-nexmark` 期望对拍**：新增 Rust 版 NEXMark ground-truth 模拟器，改用真实 WFL 规则引擎对拍；补 deferred join / 帧内跨流时间序 / join 窗口状态（q21 打通）/ 中间输出 feed 下游 + 并查集分组（q13 双规则链）；`known-diff` 机制（q12/q17）；按 auction 分片并行（100M 5min→44s）。
- **`diff` 命令**：分层文件比对（L1 哈希相同性 / L2 Myers 差异量 / L3 `--detail` 定位）。
- **终端进度条**：`gen-nexmark` / `verify-nexmark`（stderr、仅 TTY）；非 TTY 降级输出完成摘要。
- **`send-arrow` 注入控制**：`--rate-bytes` 限速（默认 0=不限速）；1MiB 大缓冲 TCP copy（替代 8KiB）。

### 性能诊断（perf-diag）

- **哨兵四元组体系**：`wfgen`/`wfusion` 支持 `--perf-diag` 驱动；`send-arrow`/`stream` `--sentinel <n>` 在数据末尾追加 `__wf_sentinel` 完成帧（分连接哨兵），用于精确 EPS/CPU 统计。

### wfadm

- `wfadm init` 自动生成 `business.d/sentinel.toml`（perf-diag 哨兵落盘组）；docker 默认设置补 sentinel sink 模板。

## [0.3.1]

### 引擎（对齐 wp-reactor 1.0.2）

- 对齐 `wp-reactor` v1.0.2，预读预算（`parse_buffer_bytes`）改用内容字节记账：
  - **记账单位修正**：预算不再按解码后 Arrow 内存计（IPC 解码会结构性高估真实内存 ~10×，把管线槽位卡死），改按内容字节（≈ wire）计，与窗口记账口径一致；
  - **默认 256MB → 128MB**：避开 256MB 的 12-14GB RSS 平台，实测吞吐不降反微升（q1 100M 6.13M / RSS 5.88GB）；要高吞吐显式调大（512MB-2GB 为甜点，4GB 过度缓冲反而退化）。

### wfgen

- **`shard-frames` 分片文件 + 多连接回放**：`shard-frames` 把一个帧文件按键拆成 N 个分片文件（`--shards` / `--shard-keys`，同 key 必落同一文件）；`send-arrow --shard-files` 让每条 TCP 连接 raw-copy 一个分片文件、零解码回放，同 key 同连接（键闭包），有状态规则也安全——多连接供给并发（C-UCP）的正确打开方式。
- **修复流结尾丢帧**：一个流结束时，剩余不足一帧的行以前被打成 `tail` 标签，引擎按标签路由时整帧丢弃（100M 丢 1.4M 行，bench 卡在超时等待）。现在结尾行沿用原流标签落帧，不再丢数据。

## [0.3.0 Unreleased]

### 引擎（对齐 wp-reactor 1.0.0）

- 对齐 `wp-reactor` v1.0.0（本地 `crates/wf-*` 路径），获得规则分片聚合与共享资源约束：
  - **`conv` 规则可跨 shard 聚合**：fixed 窗口带 `conv`（sort/top/dedup/where）的规则现在可分片，各 shard 的 close 输出经水位 barrier 汇聚后在合并批上做全局 `apply_conv`（全局 top-N / sort），再统一限流输出；EOS 排空为完整数据出口，cancel 丢弃未 seal 部分桶。
  - **跨 shard 共享限流/预算**：`max_throttle` / `max_instances` / `max_memory_bytes` 由各 shard 独立执行改为 `SharedLimits` 共享原子约束（限流为共享滑窗、`max_instances` 精确 CAS、FailRule 规则级 latch），`rule_instances` 指标跨 shard 求和。
  - 语义修复：`max_instances` 分片下精确（原 read-then-act 可超限 ≤shard_count-1）；conv 阶段超限按 `on_exceed` 分派（FailRule 正确 latch）；`shards=1` 行为不变。

### 语言（WFL）

- `on event<accu>` 窗口内累积：达到阈值后，窗口内计数与证据持续累积、不清零，后续每条满足条件的事件都触发一次输出，展示运行累计值与全部证据，直到窗口过期才整体重启（对齐 `wp-reactor` v0.4.0）。

### 示例

- `ssh_brute_force` 示例改用 `on event<accu>`：检测到爆破后（count >= 10）每次失败登录都触发，输出运行累计 count 与逐条递增的证据。

### wfgen

- `--no-wfl` 跳过整个 WFL 管线（不加载/编译规则、无 injection），生成纯背景随机事件。
- `--no-oracle` 仍编译 WFL（**保留 injection `use()` 固定值**），只跳过期望输出（不产出 `.except.*` 侧车文件）。
- 规则同目录的 `_global.wfl` 声明的 `yield preset` 自动合并进规则，`yield <target> : <preset>` 可复用公共输出字段。

### wfusion

- `[metrics] console_output = false` 可关闭控制台统计日志。

## [0.1.43]

- 版本推进，对齐 `wp-reactor` v0.1.42（含其内部引擎修复）。

## [0.1.42]

- 版本推进（alpha），对齐 `wp-reactor` 内部修复；无新增用户功能。

## [0.1.41]

### 语言（WFL）

- `on event seq { ... }` 有序序列与 `on event any { ... }` 无序共现：攻击链检测，支持步间 `within` 时间约束、`not has ... within` 否定步、`consec` 严格相邻（`skip = to_next` 延后到 L3）。

### wfusion

- 输入静默时规则实例按窗口 TTL 自动过期释放，不再残留状态。

## [0.1.40]

### wfusion

- `[logging] level` 是日志等级唯一权威，不再被 `RUST_LOG` 静默覆盖；模块提级用 `[logging].modules`。

## [0.1.39]

### wfgen

- `--out` 改为可选，与 `--send` 解耦为四种组合；两者都缺时返回清晰的参数错误。
- `--no-oracle` 重命名为 `--no-wfl`（跳过整个 WFL 管线）；`--no-oracle` 保留为向后兼容别名。

## [0.1.38]

### 语言（WFL）

- 项目级 `_global.wfl` 规则 prelude：声明公共 `yield preset`，`yield <target> : <preset>` 复用。
- 字符串 helper：`sha1_n(text, n)`、`join(...)`、`join_by(sep, ...)`。
- 规则执行 DEBUG 漏斗日志与状态机 progress 诊断（便于定位规则卡在哪步）。

### wfusion

- stream window 支持 `object` / `array` / `array/T` 输入字段，`merge()` 做浅合并富化。

## [0.1.35-alpha] — 2026-07-22

### 语言（WFL）

- `object { ... }` / `array [ ... ]` 结构化字面量、`merge()`；stream window 支持结构化输入字段。

### wfadm

- `wfadm self update`（含 `self check`），安装 warp-fusion 套件。

## [0.1.34-alpha] — 2026-07-20

### wfadm

- `self update` 安装 warp-fusion 全套二进制；manifest channel 选择修复。

## [0.1.32-alpha] — 2026-07-20

### wfadm

- `self update` 默认远端 manifest URL 按 channel 选择分支（`alpha` / `beta`），避免错误读取其他分支的 manifest。

## [0.1.31-alpha] — 2026-07-19

### wfadm

- `self update` 对齐 `wpadm`：新增 `--channel` / `--updates-base-url` / `--updates-root` / `--json` / `--yes` / `--dry-run` / `--force`；更新源改用 manifest canonical target triple，修复 macOS arm64 短名 404。

## [0.1.30-alpha] — 2026-07-19

### wfusion

- 内置 `__window_miss` 诊断窗口：未知 stream schema / 缺失 stream tag 字段可通过 monitor sink 观察。

## [0.1.29-alpha] — 2026-07-14

### wfusion

- sink 组支持 `wf_meta_disable`，用 `__wfu_*` 等 wildmatch pattern 禁用元字段输出。
- admin API reload 语义：requires-restart 变更返回 `restart_required`，不再作为 409 失败。

## [0.1.28] — 2026-07-13

### 语言（WFL）

- helper：`now()` / `now_s()` / `now_ms()` / `now_us()` / `now_ns()`、`is_blank()` / `null_if_blank()` / `default_if_blank()`、`md5()` / `sha1()` / `sha256()` / `hex()` / `stable_id()`。
- 源码感知的 WFL 解析/编译诊断：出错时输出文件、行列和源码片段。

### wfusion

- `.wfs` 用 `window.stream_tag` 作为数据分发键（替换旧 `stream`）；上游 carrier 统一为 `wp_oml_name`。

## [0.1.24] — 2026-07-09

### wfusion — Admin API 发布协议对齐 wparse（Break）

- `POST /admin/v1/reloads/model` 参数改为 `wait` / `update` / `version` / `group` / `timeout_ms` / `reason`；移除旧 `full` / `update_remote` 语义。
- 非 loopback `admin_api.bind` 必须启用 TLS；`admin_api.auth.mode` 仅接受 `bearer_token`。

## [0.1.23] — 2026-07-08

### wfusion / wfadm

- daemon 支持 `update=true` 远程更新（git fetch + 版本解析 + sync managed dirs）后热重载，失败自动回滚。
- `wfadm conf update` 委托远程更新 API。

## [0.1.22] — 2026-07-07

### wfusion / wfgen

- 修复：非 loopback admin API 允许 TLS disabled 启动。
- `wfgen --version`。

## [0.1.21] — 2026-07-06

### wfusion — 路径基准变更（Break）

- 相对路径默认相对**工作目录**，不再相对配置文件所在目录。`wfusion.toml` 中的相对路径（`schemas` / `rules` / `sinks` / `sources_dir` 等）需去掉一层 `..`；`business.d/*.toml` 的 `base` 路径同理。`--work-dir` 显式指定时优先。

## [0.1.17] — 2026-07-01

### wfusion

- admin API 在线热重载：`POST /admin/v1/reloads/model`（L1 规则热替换 / L2 增量增窗 / L3 局部重建 / L4 重启）。
- **Break**: 移除 `wfusion config` 子命令（功能迁移到 `wfadm config`）。

### wfadm

- `conf update`（远程规则源同步）、`init --repo`（从远程模板初始化项目）。

## [0.1.16] — 2026-06-28

### wfusion

- **Break**: `wfusion run` 拆为 `wfusion daemon` / `wfusion batch`，`mode` 由 CLI 显式控制，不再读取配置。
- **Break**: 移除 `wfusion rule`（与 `wfl` 二进制重复）。
- admin API HTTP server（`GET /admin/v1/runtime/status`）。

### wfadm

- `check`（WFL/WFS/WFG 深度校验）、`conf diff`、`engine status` / `engine reload`、`self-update`。

## [0.1.11] — 2026-06-21

### wfgen

- 通过 `wp-core-connectors` 的 TcpArrowSink 发送数据（RFC6587 framing，匹配 wfusion `tcp_src`）。
