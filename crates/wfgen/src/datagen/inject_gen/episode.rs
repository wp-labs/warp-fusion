//! 「命中 → 静默 → 恢复」的 episode 注入（B8）。
//!
//! `hit` 用例的 `recover { … }` 块为**同一实体**在命中窗口之后追加若干个
//! **回落窗口**的事件：这些窗口的值不满足触发阈值，引擎据此把 episode 判为
//! 「条件已回落」，在 `resolve after` 到点后输出 `resolved`。
//!
//! 时间布局（按规则的 `:fixed` 窗口做 **epoch 桶对齐**，与引擎同一口径）：
//!
//! ```text
//!   [ hit bucket ] [ quiet 1 ] [ quiet 2 ] … [ quiet q ] [ tail ]
//!    ^ 命中事件      ^ 每个回落窗口 N 条非命中事件（至少 1 条，落在窗口中部）
//! ```
//!
//! `q = ceil(after / window) + 1`：`ceil(...)` 是恢复所需的连续非命中窗口数，
//! `+1` 那个窗口用来推进水位、把最后一个「需要收口的回落窗口」关掉。

use std::collections::HashMap;
use std::time::Duration;

use chrono::{DateTime, Duration as ChronoDuration, Utc};
use rand::rngs::StdRng;
use wf_lang::WindowSchema;

use super::extract::source_to_records;
use super::helpers::{
    build_event_fields_with_predicates, compute_hit_counts, generate_cluster_events,
    generate_key_values, resolve_cluster_count,
};
use super::structures::{InjectEntities, InjectOverrides, RuleStructure};
use crate::datagen::stream_gen::GenEvent;
use crate::error::{self, WfgenReason, WfgenResult};
use crate::wfg_ast::{InjectCase, RecoverBlock};

/// `recover` 的组展开：每组一份记录列表 + 每窗口条数。
type RecoverGroups = (Vec<Vec<HashMap<String, serde_json::Value>>>, Vec<u64>);

#[allow(clippy::too_many_arguments)]
pub(super) fn generate_episode_clusters(
    case: &InjectCase,
    rule_struct: &RuleStructure,
    entity_base: u64,
    schemas: &[WindowSchema],
    start: &DateTime<Utc>,
    duration: &Duration,
    rng: &mut StdRng,
    entities: &mut InjectEntities,
    overrides: &InjectOverrides,
) -> WfgenResult<Vec<GenEvent>> {
    let Some(recover) = case.recover.as_ref() else {
        return Ok(Vec::new());
    };
    if !rule_struct.joins.is_empty() {
        return error::fail(
            WfgenReason::Validation,
            format!(
                "injection case '{}' uses `recover` together with `join`: 静默窗口补 join 右行暂未支持",
                case.stream
            ),
        );
    }
    if rule_struct.steps.is_empty() {
        return error::fail(
            WfgenReason::Validation,
            format!(
                "injection case '{}' uses `recover`, but rule '{}' has no `on event` step to inject \
                 (recover 需要一条有事件步的 match 规则)",
                case.stream, case.target_rule
            ),
        );
    }
    let num_clusters = resolve_cluster_count(overrides);
    if num_clusters == 0 {
        return Ok(Vec::new());
    }

    let window = rule_struct.window_dur;
    let bucket_ns = i64::try_from(window.as_nanos()).map_err(|_| {
        error::error(
            WfgenReason::Validation,
            format!(
                "rule window {:?} is too large for episode generation",
                window
            ),
        )
    })?;
    if bucket_ns <= 0 {
        return error::fail(
            WfgenReason::Validation,
            "`recover` requires a positive `:fixed` rule window",
        );
    }
    // 引擎用的是**规则里**的 `resolve after`；场景的 `for` 只能要求“多静默一会儿”，
    // 不能把恢复提前（写短了会导致回落窗口不够、引擎永不恢复）。
    let rule_after = rule_struct.resolve_after.ok_or_else(|| {
        error::error(
            WfgenReason::Validation,
            format!(
                "injection case '{}' uses `recover`, but rule '{}' does not declare `resolve after` \
                 (an episode can only be resolved by a rule that declares `resolve after`)",
                case.stream, case.target_rule
            ),
        )
    })?;
    // `resolve ... wall` 用处理墙钟度量，不可确定性重放/对拍（oracle 不会注入处理墙钟）。
    if rule_struct.resolve_wall {
        return error::fail(
            WfgenReason::Validation,
            format!(
                "injection case '{}' uses `recover`, but rule '{}' declares `resolve ... wall`: \
                 wall-clock recovery is non-deterministic and cannot be verified against the oracle",
                case.stream, case.target_rule
            ),
        );
    }
    let after = match recover.after {
        Some(d) if d < rule_after => {
            return error::fail(
                WfgenReason::Validation,
                format!(
                    "injection case '{}': `recover for {:?}` is shorter than the rule's `resolve after {:?}`; \
                     the engine will not resolve in time (use `for` >= the rule value, or omit it)",
                    case.stream, d, rule_after
                ),
            );
        }
        Some(d) => d,
        None => rule_after,
    };

    let start_ns = start
        .timestamp_nanos_opt()
        .ok_or_else(|| error::error(WfgenReason::Validation, "scenario start is out of range"))?;

    // 需要的连续非命中窗口数 + 1 个推进水位的尾窗。
    let bucket_ns_u128 = window.as_nanos();
    let after_ns = after.as_nanos();
    let needed = after_ns.div_ceil(bucket_ns_u128).max(1) as i64;
    let quiet_windows = needed + 1;

    // 命中桶：严格位于 start 之后的第一个完整 epoch 桶。
    let first_bucket = start_ns.div_euclid(bucket_ns) + 1;
    let hit_start_ns = first_bucket.saturating_mul(bucket_ns);

    let duration_ns = i64::try_from(duration.as_nanos()).unwrap_or(i64::MAX);
    let episode_end_ns = hit_start_ns.saturating_add((quiet_windows + 1).saturating_mul(bucket_ns));
    let scenario_end_ns = start_ns.saturating_add(duration_ns);
    if episode_end_ns > scenario_end_ns {
        return error::fail(
            WfgenReason::Validation,
            format!(
                "injection case '{}': scenario duration {:?} is too short for episode \
                 (need ≥ {:?} after the first bucket: hit + {quiet_windows} quiet window(s) for `resolve after {:?}`)",
                case.stream,
                duration,
                Duration::from_nanos((episode_end_ns - start_ns).max(0) as u64),
                after,
            ),
        );
    }

    let step_event_counts = compute_hit_counts(&rule_struct.steps, overrides)?;

    let first_step = &rule_struct.steps[0];
    let schema = schemas
        .iter()
        .find(|s| s.name == first_step.window_name)
        .ok_or_else(|| {
            error::error(
                WfgenReason::Validation,
                format!("schema not found for '{}'", first_step.window_name),
            )
        })?;
    let stream_name = schema
        .streams
        .first()
        .cloned()
        .unwrap_or_else(|| schema.name.clone());

    let (group_records, group_counts) =
        recover_group_records(recover, case, &first_step.filter_overrides)?;

    let mut events = Vec::new();

    // 命中簇整体压进一个 epoch 桶内（10%~90%），避开桶边界。
    let inset_ns = bucket_ns / 10;
    let hit_gen_start_ns = hit_start_ns + inset_ns;
    let cluster_start_secs = (hit_gen_start_ns - start_ns) as f64 / 1e9;
    let hit_gen_window_secs = (bucket_ns as f64 * 0.8) / 1e9;

    for entity_counter in 0..num_clusters {
        let entity_id = entity_base + entity_counter;
        let mut key_overrides = generate_key_values(
            &rule_struct.entity_key_fields(overrides.entity_field.as_deref()),
            entity_id,
            "episode",
            schemas,
            &rule_struct.steps,
        );
        rule_struct.mirror_join_keys(&mut key_overrides);
        entities.record_entity(
            case,
            rule_struct,
            entity_id,
            entity_counter + 1,
            &key_overrides,
            &step_event_counts,
        );

        generate_cluster_events(
            &rule_struct.steps,
            &step_event_counts,
            &key_overrides,
            &overrides.use_steps,
            &overrides.joins,
            &rule_struct.joins,
            cluster_start_secs,
            hit_gen_window_secs,
            schemas,
            start,
            rng,
            &mut events,
        )?;

        // 静默窗口：每个窗口中部放 N 条非命中事件。
        for k in 1..=quiet_windows {
            let window_start_ns = hit_start_ns + k.saturating_mul(bucket_ns);
            for (records, count) in group_records.iter().zip(group_counts.iter()) {
                if *count == 0 || records.is_empty() {
                    continue;
                }
                for i in 0..*count {
                    let offset = bucket_ns * (i as i64 + 1) / (*count as i64 + 1);
                    let ts_ns = window_start_ns + offset;
                    let ts = *start + ChronoDuration::nanoseconds(ts_ns - start_ns);
                    let predicates = &records[(i as usize) % records.len()];
                    let fields = build_event_fields_with_predicates(
                        schema,
                        &key_overrides,
                        &first_step.filter_overrides,
                        predicates,
                        &ts,
                        rng,
                    );
                    events.push(GenEvent {
                        stream_name: stream_name.clone(),
                        window_name: first_step.window_name.clone(),
                        timestamp: ts,
                        fields,
                    });
                }
            }
        }
    }

    Ok(events)
}

/// `recover { … }` 的组 → (记录列表, 每窗口条数)；任何一组条数为 0 或记录为空都报错。
///
/// 同时校验回落值不与 bind filter 冲突：冲突的记录根本进不了规则窗口，那个回落
/// 窗口就没有实例、`resolve after` 不会推进（静默地永不恢复）。
fn recover_group_records(
    recover: &RecoverBlock,
    case: &InjectCase,
    filter_overrides: &HashMap<String, serde_json::Value>,
) -> WfgenResult<RecoverGroups> {
    let mut records = Vec::with_capacity(recover.groups.len());
    let mut counts = Vec::with_capacity(recover.groups.len());
    for (idx, group) in recover.groups.iter().enumerate() {
        if group.count == 0 {
            return error::fail(
                WfgenReason::Validation,
                format!(
                    "injection case '{}' `recover` group {} count must be greater than 0",
                    case.stream,
                    idx + 1
                ),
            );
        }
        let group_records = source_to_records(&group.source)?;
        if group_records.is_empty() {
            return error::fail(
                WfgenReason::Validation,
                format!(
                    "injection case '{}' `recover` group {} has no values",
                    case.stream,
                    idx + 1
                ),
            );
        }
        for (record_idx, record) in group_records.iter().enumerate() {
            for (field, expected) in filter_overrides {
                if let Some(actual) = record.get(field)
                    && actual != expected
                {
                    return error::fail(
                        WfgenReason::Validation,
                        format!(
                            "injection case '{}' `recover` group {} record {} field '{}' conflicts \
                             with the rule bind filter: recover has {}, rule requires {} (the event \
                             would never enter the window, so the episode cannot recover)",
                            case.stream,
                            idx + 1,
                            record_idx + 1,
                            field,
                            actual,
                            expected,
                        ),
                    );
                }
            }
        }
        records.push(group_records);
        counts.push(group.count);
    }
    if counts.iter().all(|c| *c == 0) {
        return error::fail(
            WfgenReason::Validation,
            format!(
                "injection case '{}' `recover` block injects no events",
                case.stream
            ),
        );
    }
    Ok((records, counts))
}
