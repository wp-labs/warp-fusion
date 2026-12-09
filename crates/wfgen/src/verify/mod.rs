mod matching;
mod types;

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use crate::oracle::OracleAlert;

// Re-export public types so external API is unchanged.
pub use types::{ActualAlert, AlertDetail, MismatchDetail, VerifyReport, VerifySummary};

use matching::greedy_match;

/// Match key for grouping alerts.
type MatchKey = (String, String, String, String);

/// 两侧都没有可比对告警（「空对空」）时的裁定策略。
///
/// 历史上的 `status = pass`（nothing to compare → no diffs → pass）会把
/// 「期望生成 / 断言根本没跑」读成一盏绿灯（q15/q16 的“注入断言空转”就是这么
/// 溜过去的）。无证据默认**不是**通过，要放行必须显式声明。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmptyPolicy {
    /// 默认：无证据 → `fail`（退出码非 0）。
    Deny,
    /// `--allow-empty`：显式接受空输入，`status = pass` 且报告 `empty = true`。
    Allow,
}

/// Compare actual alerts against oracle (expected) alerts.
///
/// Algorithm:
/// 1. **剔除中间管道输出**（`intermediate == true`）：yield target 被下游规则 bind 的
///    yield（如 q4a→`auction_finals`、q13a→`bid_mod`）**不落 sink**——引擎 `emit()`
///    对 `intermediate_targets` 提前 `return`，只回灌窗口给下游规则（见
///    `wf-runtime/engine_task/rule_task/rule_task_emit.rs`）。它们不在实际告警流里，
///    参与比较只会永远报 `missing`（q4 的"已知差异"就是这个）。
///    改 sink 配置没有用——`windows = ["*"]` 的全量组也拿不到它们。
/// 2. Group both sides by match key `(rule_name, entity_type, entity_id, origin)`.
/// 3. Within each group, greedily pair by nearest time.
/// 4. Paired alerts with `|time_diff| > time_tolerance` or `|score_diff| > score_tolerance`
///    count as field_mismatch.
/// 5. Unpaired expected → missing, unpaired actual → unexpected.
/// 6. Status = "pass" iff missing == 0 && unexpected == 0 && field_mismatch == 0
///    **且有证据**（两侧至少一侧有可比对的告警）——见 [`EmptyPolicy`]。
pub fn verify(
    expected: &[OracleAlert],
    actual: &[ActualAlert],
    score_tolerance: f64,
    time_tolerance_secs: f64,
    empty_policy: EmptyPolicy,
) -> VerifyReport {
    let sink_expected: Vec<&OracleAlert> = expected.iter().filter(|a| !a.intermediate).collect();
    let skipped_intermediate = expected.len() - sink_expected.len();
    let expected_groups = group_expected(&sink_expected);
    let actual_groups = group_actual(actual);

    // 无证据 = 两侧都没有可比对的告警。空对空没有 `missing/unexpected` 可言，
    // 因此 `status` 不能只看计数。
    let empty = sink_expected.is_empty() && actual.is_empty();

    let mut matched = 0usize;
    let mut missing = 0usize;
    let mut unexpected = 0usize;
    let mut field_mismatch = 0usize;

    let mut missing_details = Vec::new();
    let mut unexpected_details = Vec::new();
    let mut mismatch_details = Vec::new();

    // Collect all keys from both sides
    let mut all_keys: Vec<MatchKey> = Vec::new();
    for k in expected_groups.keys() {
        all_keys.push(k.clone());
    }
    for k in actual_groups.keys() {
        if !expected_groups.contains_key(k) {
            all_keys.push(k.clone());
        }
    }

    for key in &all_keys {
        let exp_list = expected_groups.get(key);
        let act_list = actual_groups.get(key);

        match (exp_list, act_list) {
            (Some(exp), Some(act)) => {
                let result = greedy_match(exp, act, score_tolerance, time_tolerance_secs);
                matched += result.matched;
                field_mismatch += result.mismatches.len();
                missing += result.missing_indices.len();
                unexpected += result.unexpected_indices.len();

                for &idx in &result.missing_indices {
                    missing_details.push(AlertDetail {
                        rule_name: exp[idx].rule_name.clone(),
                        entity_type: exp[idx].entity_type.clone(),
                        entity_id: exp[idx].entity_id.clone(),
                        score: exp[idx].score,
                        time: exp[idx].emit_time.clone(),
                    });
                }
                for &idx in &result.unexpected_indices {
                    unexpected_details.push(AlertDetail {
                        rule_name: act[idx].rule_name.clone(),
                        entity_type: act[idx].entity_type.clone(),
                        entity_id: act[idx].entity_id.clone(),
                        score: act[idx].score,
                        time: act[idx].fired_at.clone(),
                    });
                }
                for &(exp_idx, act_idx, ref reason) in &result.mismatches {
                    mismatch_details.push(MismatchDetail {
                        rule_name: exp[exp_idx].rule_name.clone(),
                        entity_type: exp[exp_idx].entity_type.clone(),
                        entity_id: exp[exp_idx].entity_id.clone(),
                        expected_score: exp[exp_idx].score,
                        actual_score: act[act_idx].score,
                        expected_time: exp[exp_idx].emit_time.clone(),
                        actual_time: act[act_idx].fired_at.clone(),
                        reason: reason.clone(),
                    });
                }
            }
            (Some(exp), None) => {
                missing += exp.len();
                for e in exp {
                    missing_details.push(AlertDetail {
                        rule_name: e.rule_name.clone(),
                        entity_type: e.entity_type.clone(),
                        entity_id: e.entity_id.clone(),
                        score: e.score,
                        time: e.emit_time.clone(),
                    });
                }
            }
            (None, Some(act)) => {
                unexpected += act.len();
                for a in act {
                    unexpected_details.push(AlertDetail {
                        rule_name: a.rule_name.clone(),
                        entity_type: a.entity_type.clone(),
                        entity_id: a.entity_id.clone(),
                        score: a.score,
                        time: a.fired_at.clone(),
                    });
                }
            }
            (None, None) => {}
        }
    }

    // 无证据时的裁定不看计数（空输入没有计数可言）：`pass` 只能来自显式放行。
    let status = if empty {
        match empty_policy {
            EmptyPolicy::Allow => "pass",
            EmptyPolicy::Deny => "fail",
        }
        .to_string()
    } else if missing == 0 && unexpected == 0 && field_mismatch == 0 {
        "pass".to_string()
    } else {
        "fail".to_string()
    };

    VerifyReport {
        schema: "wfgen-verify-report/v2".to_string(),
        status,
        empty,
        note: empty_note(empty, empty_policy, skipped_intermediate),
        summary: VerifySummary {
            expected_total: sink_expected.len(),
            expected_skipped_intermediate: skipped_intermediate,
            actual_total: actual.len(),
            matched,
            missing,
            unexpected,
            field_mismatch,
        },
        missing_details,
        unexpected_details,
        mismatch_details,
    }
}

/// 空输入说明（只在无证据时出现）：把「为什么没有证据」和「怎么放行」写清楚。
fn empty_note(empty: bool, policy: EmptyPolicy, skipped_intermediate: usize) -> Option<String> {
    if !empty {
        return None;
    }
    let cause = if skipped_intermediate > 0 {
        format!(
            "expectation side had {} alert(s), all of them intermediate pipeline output \
             (never reaches a sink); actual side had none",
            skipped_intermediate
        )
    } else {
        "both sides are empty".to_string()
    };
    Some(match policy {
        EmptyPolicy::Allow => format!(
            "no evidence ({cause}) - accepted by --allow-empty; this is NOT an correctness check"
        ),
        EmptyPolicy::Deny => format!(
            "no evidence ({cause}) - an empty comparison is not a pass; \
             check that expectation generation and assertions really ran, \
             or pass --allow-empty to accept it explicitly"
        ),
    })
}

// ---------------------------------------------------------------------------
// Grouping
// ---------------------------------------------------------------------------

fn match_key_expected(a: &OracleAlert) -> MatchKey {
    (
        a.rule_name.clone(),
        a.entity_type.clone(),
        a.entity_id.clone(),
        a.origin.clone(),
    )
}

fn match_key_actual(a: &ActualAlert) -> MatchKey {
    (
        a.rule_name.clone(),
        a.entity_type.clone(),
        a.entity_id.clone(),
        a.origin.clone(),
    )
}

fn group_expected<'a>(alerts: &'a [&'a OracleAlert]) -> HashMap<MatchKey, Vec<&'a OracleAlert>> {
    let mut map: HashMap<MatchKey, Vec<&OracleAlert>> = HashMap::new();
    for a in alerts {
        map.entry(match_key_expected(a)).or_default().push(a);
    }
    map
}

fn group_actual(alerts: &[ActualAlert]) -> HashMap<MatchKey, Vec<&ActualAlert>> {
    let mut map: HashMap<MatchKey, Vec<&ActualAlert>> = HashMap::new();
    for a in alerts {
        map.entry(match_key_actual(a)).or_default().push(a);
    }
    map
}
