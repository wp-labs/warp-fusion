mod compat;
mod entity_dist;
mod event;
mod fault;
mod inject;
mod replay;

use std::time::Duration;

use wf_lang::ast::{
    BinOp, CloseMode, CmpOp, Expr, FieldRef, FieldSelector, MatchMode, Measure, Transform,
};
use wf_lang::plan::{
    AggPlan, BindPlan, BranchPlan, EachPlan, EntityPlan, MatchPlan, RulePlan, ScorePlan, StepPlan,
    WindowSpec, YieldPlan,
};
use wf_lang::{BaseType, FieldDef, FieldType, WindowSchema};

use super::generate;
use crate::wfg_parser::parse_wfg;

fn make_login_schema() -> WindowSchema {
    WindowSchema {
        name: "LoginWindow".to_string(),
        streams: vec!["login_events".to_string()],
        time_field: Some("timestamp".to_string()),
        over: Duration::from_secs(300),
        fields: vec![
            FieldDef {
                name: "timestamp".to_string(),
                field_type: FieldType::Base(BaseType::Time),
            },
            FieldDef {
                name: "src_ip".to_string(),
                field_type: FieldType::Base(BaseType::Ip),
            },
            FieldDef {
                name: "username".to_string(),
                field_type: FieldType::Base(BaseType::Chars),
            },
            FieldDef {
                name: "success".to_string(),
                field_type: FieldType::Base(BaseType::Bool),
            },
            FieldDef {
                name: "attempts".to_string(),
                field_type: FieldType::Base(BaseType::Digit),
            },
            FieldDef {
                name: "dport".to_string(),
                field_type: FieldType::Base(BaseType::Digit),
            },
            FieldDef {
                name: "score".to_string(),
                field_type: FieldType::Base(BaseType::Float),
            },
            FieldDef {
                name: "request_id".to_string(),
                field_type: FieldType::Base(BaseType::Hex),
            },
        ],
    }
}

fn make_brute_force_plan() -> RulePlan {
    RulePlan {
        meta: Default::default(),
        name: "brute_force".to_string(),
        binds: vec![BindPlan {
            alias: "fail".to_string(),
            window: "LoginWindow".to_string(),
            filter: None,
        }],
        lets: Vec::new(),
        match_plan: MatchPlan {
            key_exprs: Vec::new(),
            keys: vec![FieldRef::Simple("src_ip".to_string())],
            key_map: None,
            key_join: None,
            window_spec: WindowSpec::Sliding(Duration::from_secs(300)),
            event_steps: vec![StepPlan {
                combine: Default::default(),
                branches: vec![BranchPlan {
                    label: Some("fail_count".to_string()),
                    source: "fail".to_string(),
                    field: None,
                    guard: None,
                    agg: AggPlan {
                        transforms: vec![],
                        measure: Measure::Count,
                        cmp: CmpOp::Ge,
                        threshold: Expr::Number(5.0),
                    },
                }],
            }],
            close_steps: vec![],
            close_mode: CloseMode::Or,
            match_mode: MatchMode::Seq,
            accu: false,
            seq: None,
            tracked_bind_aliases: std::collections::HashSet::new(),
            tracked_bind_fields: std::collections::HashMap::new(),
            tracked_plain_fields: std::collections::HashSet::new(),
            field_modes: Default::default(),
            resolve: None,
            needs_field_history: false,
            trigger_event_needed: false,
        },
        each_plan: None,
        joins: vec![],
        r#where: None,
        entity_plan: EntityPlan {
            entity_type: "ip".to_string(),
            entity_id_expr: Expr::Field(FieldRef::Simple("src_ip".to_string())),
        },
        yield_plan: YieldPlan {
            target: "alerts".to_string(),
            version: None,
            fields: vec![],
        },
        score_plan: ScorePlan {
            expr: Expr::Number(85.0),
        },
        pattern_origin: None,
        conv_plan: None,
        limits_plan: None,
        conv_window: None,
        stats_plan: None,
    }
}

/// Rule with a filter constraint: success == false
fn make_auth_fail_plan() -> RulePlan {
    RulePlan {
        meta: Default::default(),
        name: "auth_fail_rule".to_string(),
        binds: vec![BindPlan {
            alias: "auth_fail".to_string(),
            window: "LoginWindow".to_string(),
            filter: Some(Expr::BinOp {
                op: wf_lang::ast::BinOp::Eq,
                left: Box::new(Expr::Field(FieldRef::Simple("success".to_string()))),
                right: Box::new(Expr::Bool(false)),
            }),
        }],
        lets: Vec::new(),
        match_plan: MatchPlan {
            key_exprs: Vec::new(),
            keys: vec![FieldRef::Simple("src_ip".to_string())],
            key_map: None,
            key_join: None,
            window_spec: WindowSpec::Sliding(Duration::from_secs(300)),
            event_steps: vec![StepPlan {
                combine: Default::default(),
                branches: vec![BranchPlan {
                    label: Some("fail_count".to_string()),
                    source: "auth_fail".to_string(),
                    field: None,
                    guard: None,
                    agg: AggPlan {
                        transforms: vec![],
                        measure: Measure::Count,
                        cmp: CmpOp::Ge,
                        threshold: Expr::Number(5.0),
                    },
                }],
            }],
            close_steps: vec![],
            close_mode: CloseMode::Or,
            match_mode: MatchMode::Seq,
            accu: false,
            seq: None,
            tracked_bind_aliases: std::collections::HashSet::new(),
            tracked_bind_fields: std::collections::HashMap::new(),
            tracked_plain_fields: std::collections::HashSet::new(),
            field_modes: Default::default(),
            resolve: None,
            needs_field_history: false,
            trigger_event_needed: false,
        },
        each_plan: None,
        joins: vec![],
        r#where: None,
        entity_plan: EntityPlan {
            entity_type: "ip".to_string(),
            entity_id_expr: Expr::Field(FieldRef::Simple("src_ip".to_string())),
        },
        yield_plan: YieldPlan {
            target: "alerts".to_string(),
            version: None,
            fields: vec![],
        },
        score_plan: ScorePlan {
            expr: Expr::Number(90.0),
        },
        pattern_origin: None,
        conv_plan: None,
        limits_plan: None,
        conv_window: None,
        stats_plan: None,
    }
}

/// Two-step rule on a single bind:
/// step1 requires success=false, then step2 requires success=true.
fn make_bool_chain_plan() -> RulePlan {
    RulePlan {
        meta: Default::default(),
        name: "bool_chain".to_string(),
        binds: vec![BindPlan {
            alias: "evt".to_string(),
            window: "LoginWindow".to_string(),
            filter: None,
        }],
        lets: Vec::new(),
        match_plan: MatchPlan {
            key_exprs: Vec::new(),
            keys: vec![FieldRef::Simple("username".to_string())],
            key_map: None,
            key_join: None,
            window_spec: WindowSpec::Sliding(Duration::from_secs(300)),
            event_steps: vec![
                StepPlan {
                    combine: Default::default(),
                    branches: vec![BranchPlan {
                        label: Some("step1".to_string()),
                        source: "evt".to_string(),
                        field: None,
                        guard: Some(Expr::BinOp {
                            op: BinOp::Eq,
                            left: Box::new(Expr::Field(FieldRef::Simple("success".to_string()))),
                            right: Box::new(Expr::Bool(false)),
                        }),
                        agg: AggPlan {
                            transforms: vec![],
                            measure: Measure::Count,
                            cmp: CmpOp::Ge,
                            threshold: Expr::Number(1.0),
                        },
                    }],
                },
                StepPlan {
                    combine: Default::default(),
                    branches: vec![BranchPlan {
                        label: Some("step2".to_string()),
                        source: "evt".to_string(),
                        field: None,
                        guard: Some(Expr::BinOp {
                            op: BinOp::Eq,
                            left: Box::new(Expr::Field(FieldRef::Simple("success".to_string()))),
                            right: Box::new(Expr::Bool(true)),
                        }),
                        agg: AggPlan {
                            transforms: vec![],
                            measure: Measure::Count,
                            cmp: CmpOp::Ge,
                            threshold: Expr::Number(1.0),
                        },
                    }],
                },
            ],
            close_steps: vec![],
            close_mode: CloseMode::Or,
            match_mode: MatchMode::Seq,
            accu: false,
            seq: None,
            tracked_bind_aliases: std::collections::HashSet::new(),
            tracked_bind_fields: std::collections::HashMap::new(),
            tracked_plain_fields: std::collections::HashSet::new(),
            field_modes: Default::default(),
            resolve: None,
            needs_field_history: false,
            trigger_event_needed: false,
        },
        each_plan: None,
        joins: vec![],
        r#where: None,
        entity_plan: EntityPlan {
            entity_type: "user".to_string(),
            entity_id_expr: Expr::Field(FieldRef::Simple("username".to_string())),
        },
        yield_plan: YieldPlan {
            target: "alerts".to_string(),
            version: None,
            fields: vec![],
        },
        score_plan: ScorePlan {
            expr: Expr::Number(70.0),
        },
        pattern_origin: None,
        conv_plan: None,
        limits_plan: None,
        conv_window: None,
        stats_plan: None,
    }
}

fn make_distinct_close_plan() -> RulePlan {
    RulePlan {
        meta: Default::default(),
        name: "distinct_close".to_string(),
        binds: vec![BindPlan {
            alias: "evt".to_string(),
            window: "LoginWindow".to_string(),
            filter: None,
        }],
        lets: Vec::new(),
        match_plan: MatchPlan {
            key_exprs: Vec::new(),
            keys: vec![FieldRef::Simple("src_ip".to_string())],
            key_map: None,
            key_join: None,
            window_spec: WindowSpec::Fixed(Duration::from_secs(300)),
            event_steps: vec![StepPlan {
                combine: Default::default(),
                branches: vec![BranchPlan {
                    label: Some("seen".to_string()),
                    source: "evt".to_string(),
                    field: None,
                    guard: None,
                    agg: AggPlan {
                        transforms: vec![],
                        measure: Measure::Count,
                        cmp: CmpOp::Ge,
                        threshold: Expr::Number(1.0),
                    },
                }],
            }],
            close_steps: vec![StepPlan {
                combine: Default::default(),
                branches: vec![BranchPlan {
                    label: Some("ports".to_string()),
                    source: "evt".to_string(),
                    field: Some(FieldSelector::Dot("dport".to_string())),
                    guard: None,
                    agg: AggPlan {
                        transforms: vec![Transform::Distinct],
                        measure: Measure::Count,
                        cmp: CmpOp::Ge,
                        threshold: Expr::Number(3.0),
                    },
                }],
            }],
            close_mode: CloseMode::And,
            match_mode: MatchMode::Seq,
            accu: false,
            seq: None,
            tracked_bind_aliases: std::collections::HashSet::new(),
            tracked_bind_fields: std::collections::HashMap::new(),
            tracked_plain_fields: std::collections::HashSet::new(),
            field_modes: Default::default(),
            resolve: None,
            needs_field_history: true,
            trigger_event_needed: true,
        },
        each_plan: None,
        joins: vec![],
        r#where: None,
        entity_plan: EntityPlan {
            entity_type: "ip".to_string(),
            entity_id_expr: Expr::Field(FieldRef::Simple("src_ip".to_string())),
        },
        yield_plan: YieldPlan {
            target: "alerts".to_string(),
            version: None,
            fields: vec![],
        },
        score_plan: ScorePlan {
            expr: Expr::Number(80.0),
        },
        pattern_origin: None,
        conv_plan: None,
        limits_plan: None,
        conv_window: None,
        stats_plan: None,
    }
}

fn make_chain_attack_plan() -> RulePlan {
    RulePlan {
        meta: Default::default(),
        name: "chain_attack".to_string(),
        binds: vec![
            BindPlan {
                alias: "scan".to_string(),
                window: "LoginWindow".to_string(),
                filter: Some(Expr::BinOp {
                    op: BinOp::Eq,
                    left: Box::new(Expr::Field(FieldRef::Simple("success".to_string()))),
                    right: Box::new(Expr::Bool(false)),
                }),
            },
            BindPlan {
                alias: "login".to_string(),
                window: "LoginWindow".to_string(),
                filter: Some(Expr::BinOp {
                    op: BinOp::Eq,
                    left: Box::new(Expr::Field(FieldRef::Simple("success".to_string()))),
                    right: Box::new(Expr::Bool(true)),
                }),
            },
        ],
        lets: Vec::new(),
        match_plan: MatchPlan {
            key_exprs: Vec::new(),
            keys: vec![FieldRef::Simple("src_ip".to_string())],
            key_map: None,
            key_join: None,
            window_spec: WindowSpec::Sliding(Duration::from_secs(300)),
            event_steps: vec![
                StepPlan {
                    combine: Default::default(),
                    branches: vec![BranchPlan {
                        label: Some("scan_count".to_string()),
                        source: "scan".to_string(),
                        field: None,
                        guard: None,
                        agg: AggPlan {
                            transforms: vec![],
                            measure: Measure::Count,
                            cmp: CmpOp::Ge,
                            threshold: Expr::Number(5.0),
                        },
                    }],
                },
                StepPlan {
                    combine: Default::default(),
                    branches: vec![BranchPlan {
                        label: Some("login_count".to_string()),
                        source: "login".to_string(),
                        field: None,
                        guard: None,
                        agg: AggPlan {
                            transforms: vec![],
                            measure: Measure::Count,
                            cmp: CmpOp::Ge,
                            threshold: Expr::Number(3.0),
                        },
                    }],
                },
            ],
            close_steps: vec![],
            close_mode: CloseMode::Or,
            match_mode: MatchMode::Seq,
            accu: false,
            seq: None,
            tracked_bind_aliases: std::collections::HashSet::new(),
            tracked_bind_fields: std::collections::HashMap::new(),
            tracked_plain_fields: std::collections::HashSet::new(),
            field_modes: Default::default(),
            resolve: None,
            needs_field_history: false,
            trigger_event_needed: false,
        },
        each_plan: None,
        joins: vec![],
        r#where: None,
        entity_plan: EntityPlan {
            entity_type: "ip".to_string(),
            entity_id_expr: Expr::Field(FieldRef::Simple("src_ip".to_string())),
        },
        yield_plan: YieldPlan {
            target: "alerts".to_string(),
            version: None,
            fields: vec![],
        },
        score_plan: ScorePlan {
            expr: Expr::Number(90.0),
        },
        pattern_origin: None,
        conv_plan: None,
        limits_plan: None,
        conv_window: None,
        stats_plan: None,
    }
}

/// 规则 bind 的 window 与场景 stream 的 window 不一致：注入无法映射到任何步骤。
fn make_other_window_plan() -> RulePlan {
    let mut plan = make_brute_force_plan();
    plan.name = "other_window".to_string();
    plan.binds[0].window = "OtherWindow".to_string();
    plan
}

/// `on each` 规则（无状态、逐事件告警）：没有 match 块，编译器给 `match_plan`
/// 填 `MatchClause::placeholder()`（`Sliding(1s)`、无 keys、无 steps）；过滤条件在
/// `each_plan.filter`，实体取自 `entity(...)` 的单一字段。
///
/// 过滤器是**数值比较**（不是等值）——等值约束会被注入自动满足，
/// 数值比较才能验证 hit 是否真的命中。
fn make_each_plan() -> RulePlan {
    RulePlan {
        meta: Default::default(),
        name: "each_alert".to_string(),
        binds: vec![BindPlan {
            alias: "evt".to_string(),
            window: "LoginWindow".to_string(),
            filter: None,
        }],
        lets: Vec::new(),
        match_plan: MatchPlan {
            key_exprs: Vec::new(),
            keys: Vec::new(),
            key_map: None,
            key_join: None,
            window_spec: WindowSpec::Sliding(Duration::from_secs(1)),
            event_steps: vec![],
            close_steps: vec![],
            close_mode: CloseMode::Or,
            match_mode: MatchMode::Seq,
            accu: false,
            seq: None,
            tracked_bind_aliases: std::collections::HashSet::new(),
            tracked_bind_fields: std::collections::HashMap::new(),
            tracked_plain_fields: std::collections::HashSet::new(),
            field_modes: Default::default(),
            resolve: None,
            needs_field_history: false,
            trigger_event_needed: false,
        },
        each_plan: Some(EachPlan {
            alias: "evt".to_string(),
            filter: Some(Expr::BinOp {
                op: BinOp::Ge,
                left: Box::new(Expr::Field(FieldRef::Simple("attempts".to_string()))),
                right: Box::new(Expr::Number(100.0)),
            }),
        }),
        joins: vec![],
        r#where: None,
        entity_plan: EntityPlan {
            entity_type: "user".to_string(),
            entity_id_expr: Expr::Field(FieldRef::Simple("username".to_string())),
        },
        yield_plan: YieldPlan {
            target: "alerts".to_string(),
            version: None,
            fields: vec![],
        },
        score_plan: ScorePlan {
            expr: Expr::Number(60.0),
        },
        pattern_origin: None,
        conv_plan: None,
        limits_plan: None,
        conv_window: None,
        stats_plan: None,
    }
}
