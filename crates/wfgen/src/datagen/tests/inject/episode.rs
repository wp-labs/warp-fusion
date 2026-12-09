//! `recover { ... }`——「命中 → 静默 → 恢复」的 episode 注入（B8）。
//!
//! 生成侧要保证：同一实体先在一个 epoch 桶里命中，随后在**连续的后续桶**里各放
//! 一条非命中事件，驱动 `resolve after` 到点恢复；oracle（复用真实引擎）据此产出
//! 一条 `resolved`。

use std::time::Duration;

use chrono::{DateTime, Utc};
use wf_lang::plan::RulePlan;
use wf_lang::{BaseType, FieldDef, FieldType, WindowSchema};

use super::*;
use crate::inject_assert::entity_id_of_value;

const RESOLVE_RULE: &str = r#"rule episode_rule {
    events { fail : LoginWindow }
    match<src_ip : 5s:fixed> {
        on event { fail | count >= 3; }
        resolve after 10s { fail | count <= 1; }
    } -> score(1)
    entity(ip, fail.src_ip)
    yield alerts()
}"#;

fn alerts_schema() -> WindowSchema {
    WindowSchema {
        name: "alerts".to_string(),
        streams: vec![],
        time_field: None,
        over: Duration::from_secs(300),
        fields: vec![FieldDef {
            name: "src_ip".to_string(),
            field_type: FieldType::Base(BaseType::Chars),
        }],
    }
}

fn compile_resolve_rule(schemas: &[WindowSchema]) -> RulePlan {
    compile_rule(RESOLVE_RULE, schemas)
}

fn compile_rule(src: &str, schemas: &[WindowSchema]) -> RulePlan {
    let wfl = wf_lang::parse_wfl(src).expect("rule parse");
    let mut plans = wf_lang::compile_wfl(&wfl, schemas).expect("rule compile");
    assert_eq!(plans.len(), 1);
    plans.remove(0)
}

const RESOLVE_RULE_FILTERED: &str = r#"rule episode_filtered {
    events { fail : LoginWindow && success == false }
    match<src_ip : 5s:fixed> {
        on event { fail | count >= 3; }
        resolve after 10s { fail | count <= 1; }
    } -> score(1)
    entity(ip, fail.src_ip)
    yield alerts()
}"#;

const BUCKET_NS: i64 = 5_000_000_000;

fn bucket_of(ts: DateTime<Utc>) -> i64 {
    ts.timestamp_nanos_opt()
        .expect("ts in range")
        .div_euclid(BUCKET_NS)
}

#[test]
fn episode_injects_hit_then_quiet_in_distinct_buckets() {
    let input = r#"
#[duration=60s]
scenario episode<seed=7> {
    background { stream LoginWindow gen 1/s }
    inject {
        hit<src_ip: 2> for episode_rule LoginWindow {
            use(success=false) x 3
            recover { use(success=false) x 1 }
        }
    }
}
"#;
    let wfg = parse_wfg(input).unwrap();
    let schemas = vec![make_login_schema(), alerts_schema()];
    let plan = compile_resolve_rule(&schemas);
    let plans = vec![plan];

    let result = generate(&wfg, &schemas, &plans).unwrap();

    // resolve after 10s / 5s 窗口 → needed = 2，外加 1 个推进水位的尾窗 → 3 个回落窗口。
    let quiet_windows = 3usize;
    assert_eq!(result.inject_entities.len(), 2, "两个 hit 实体都登记断言");
    assert!(
        result.inject_entities.iter().all(|e| e.expect_resolved),
        "recover 用例的实体期望 resolved"
    );

    let value = result.inject_entities[0].value.clone();
    let mut mine: Vec<DateTime<Utc>> = result
        .events
        .iter()
        .filter(|e| e.fields.get("src_ip") == Some(&value))
        .map(|e| e.timestamp)
        .collect();
    mine.sort();
    assert_eq!(mine.len(), 3 + quiet_windows, "3 条命中 + 静默窗口各 1 条");

    // 前 3 条命中在同一个桶，后 3 条回落各占一个连续后续桶。
    let hit_bucket = bucket_of(mine[0]);
    for ts in &mine[..3] {
        assert_eq!(bucket_of(*ts), hit_bucket, "命中事件必须落在同一个桶");
    }
    let quieter: Vec<i64> = mine[3..].iter().map(|ts| bucket_of(*ts)).collect();
    assert_eq!(
        quieter,
        (1..=quiet_windows as i64)
            .map(|k| hit_bucket + k)
            .collect::<Vec<_>>(),
        "回落窗口必须连续且晚于命中桶"
    );

    // oracle（复用真实引擎）必须为该实体产出 resolved。
    let start: DateTime<Utc> = wfg.scenario.time_clause.start.parse().unwrap();
    let duration = wfg.scenario.time_clause.duration;
    let oracle = run_oracle(&result.events, &plans, &start, &duration, None).unwrap();
    let eid = entity_id_of_value(&value);
    assert!(
        oracle.alerts.iter().any(|a| {
            a.rule_name == "episode_rule" && a.entity_id == eid && a.lifecycle.status == "resolved"
        }),
        "该实体应产生 resolved；实际告警: {:?}",
        oracle
            .alerts
            .iter()
            .map(|a| {
                (
                    a.entity_id.clone(),
                    a.lifecycle.status.clone(),
                    a.origin.clone(),
                )
            })
            .collect::<Vec<_>>()
    );
}

#[test]
fn episode_generation_rejects_scenario_too_short() {
    // 5s 窗口 + resolve after 10s：至少需要 hit 桶 + 3 个回落桶 ≈ 25s，2s 装不下。
    let input = r#"
#[duration=2s]
scenario episode_short<seed=7> {
    background { stream LoginWindow gen 1/s }
    inject {
        hit<src_ip: 1> for episode_rule LoginWindow {
            use(success=false) x 3
            recover { use(success=false) x 1 }
        }
    }
}
"#;
    let wfg = parse_wfg(input).unwrap();
    let schemas = vec![make_login_schema(), alerts_schema()];
    let plans = vec![compile_resolve_rule(&schemas)];
    let err = match generate(&wfg, &schemas, &plans) {
        Ok(_) => panic!("expected generation error for too-short episode scenario"),
        Err(e) => e.detail().as_deref().unwrap_or_default().to_string(),
    };
    assert!(err.contains("too short"), "应报场景时长不足，实际: {err}");
}

#[test]
fn episode_rejects_recover_value_conflicting_with_bind_filter() {
    // 规则 bind 过滤 `success == false`，回落却写 `success = true`：事件进不了窗口，
    // 静默窗口不会推进 → 生成期就要报错，而不是静默 0 恢复。
    let input = r#"
#[duration=60s]
scenario bad_recover<seed=7> {
    background { stream LoginWindow gen 1/s }
    inject {
        hit<src_ip: 1> for episode_filtered LoginWindow {
            use(success=false) x 3
            recover { use(success=true) x 1 }
        }
    }
}
"#;
    let wfg = parse_wfg(input).unwrap();
    let schemas = vec![make_login_schema(), alerts_schema()];
    let plans = vec![compile_rule(RESOLVE_RULE_FILTERED, &schemas)];
    let err = match generate(&wfg, &schemas, &plans) {
        Ok(_) => panic!("expected filter-conflict error"),
        Err(e) => e.detail().as_deref().unwrap_or_default().to_string(),
    };
    assert!(
        err.contains("conflicts") && err.contains("bind filter"),
        "应报回落值与 bind filter 冲突，实际: {err}"
    );
}

const NO_RESOLVE_RULE: &str = r#"rule no_resolve {
    events { fail : LoginWindow }
    match<src_ip : 5s:fixed> {
        on event { fail | count >= 3; }
    } -> score(1)
    entity(ip, fail.src_ip)
    yield alerts()
}"#;

#[test]
fn episode_rejects_for_shorter_than_rule_after() {
    // 规则 resolve after 10s，场景写 `recover for 5s`：引擎不会在 5s 内恢复，
    // 生成侧必须报错（否则会少生成回落窗口、INJ3 失败）。
    let input = r#"
#[duration=60s]
scenario short_for<seed=7> {
    background { stream LoginWindow gen 1/s }
    inject {
        hit<src_ip: 1> for episode_rule LoginWindow {
            use(success=false) x 3
            recover for 5s { use(success=false) x 1 }
        }
    }
}
"#;
    let wfg = parse_wfg(input).unwrap();
    let schemas = vec![make_login_schema(), alerts_schema()];
    let plans = vec![compile_resolve_rule(&schemas)];
    let err = match generate(&wfg, &schemas, &plans) {
        Ok(_) => panic!("expected `for` shorter than rule error"),
        Err(e) => e.detail().as_deref().unwrap_or_default().to_string(),
    };
    assert!(
        err.contains("shorter than the rule"),
        "应报 `for` 短于规则 resolve after，实际: {err}"
    );
}

#[test]
fn episode_rejects_rule_without_resolve() {
    // 目标规则没有 `resolve after`：episode 永远无法恢复，生成期报错。
    let input = r#"
#[duration=60s]
scenario no_res<seed=7> {
    background { stream LoginWindow gen 1/s }
    inject {
        hit<src_ip: 1> for no_resolve LoginWindow {
            use(success=false) x 3
            recover { use(success=false) x 1 }
        }
    }
}
"#;
    let wfg = parse_wfg(input).unwrap();
    let schemas = vec![make_login_schema(), alerts_schema()];
    let plans = vec![compile_rule(NO_RESOLVE_RULE, &schemas)];
    let err = match generate(&wfg, &schemas, &plans) {
        Ok(_) => panic!("expected missing-resolve error"),
        Err(e) => e.detail().as_deref().unwrap_or_default().to_string(),
    };
    assert!(
        err.contains("does not declare"),
        "应报规则未声明 resolve after，实际: {err}"
    );
}

#[test]
fn episode_accepts_for_longer_than_rule_after() {
    // `for 20s` ≥ 规则 10s：允许（多生成几个回落窗口无副作用），oracle 仍产 resolved。
    let input = r#"
#[duration=120s]
scenario longer_for<seed=7> {
    background { stream LoginWindow gen 1/s }
    inject {
        hit<src_ip: 1> for episode_rule LoginWindow {
            use(success=false) x 3
            recover for 20s { use(success=false) x 1 }
        }
    }
}
"#;
    let wfg = parse_wfg(input).unwrap();
    let schemas = vec![make_login_schema(), alerts_schema()];
    let plans = vec![compile_resolve_rule(&schemas)];
    let result = generate(&wfg, &schemas, &plans).unwrap();

    let start: DateTime<Utc> = wfg.scenario.time_clause.start.parse().unwrap();
    let duration = wfg.scenario.time_clause.duration;
    let oracle = run_oracle(&result.events, &plans, &start, &duration, None).unwrap();
    let eid = entity_id_of_value(&result.inject_entities[0].value);
    assert!(
        oracle
            .alerts
            .iter()
            .any(|a| a.entity_id == eid && a.lifecycle.status == "resolved"),
        "更长的 for 仍应产出 resolved"
    );
}

const WALL_RESOLVE_RULE: &str = r#"rule wall_rule {
    events { fail : LoginWindow }
    match<src_ip : 5s:fixed> {
        on event { fail | count >= 3; }
        resolve after 10s { fail | count <= 1; } wall
    } -> score(1)
    entity(ip, fail.src_ip)
    yield alerts()
}"#;

#[test]
fn episode_rejects_wall_clock_resolve() {
    // `resolve ... wall` 依赖处理墙钟、不可确定性重放，oracle 无法对拍 → 生成期拒绝。
    let input = r#"
#[duration=60s]
scenario wall_ep<seed=7> {
    background { stream LoginWindow gen 1/s }
    inject {
        hit<src_ip: 1> for wall_rule LoginWindow {
            use(success=false) x 3
            recover { use(success=false) x 1 }
        }
    }
}
"#;
    let wfg = parse_wfg(input).unwrap();
    let schemas = vec![make_login_schema(), alerts_schema()];
    let plans = vec![compile_rule(WALL_RESOLVE_RULE, &schemas)];
    let err = match generate(&wfg, &schemas, &plans) {
        Ok(_) => panic!("expected wall-clock rejection"),
        Err(e) => e.detail().as_deref().unwrap_or_default().to_string(),
    };
    assert!(
        err.contains("wall-clock") || err.contains("resolve ... wall"),
        "应拒绝 wall 时钟规则，实际: {err}"
    );
}
