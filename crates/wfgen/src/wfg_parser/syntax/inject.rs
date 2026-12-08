use winnow::combinator::{alt, cut_err, opt};
use winnow::error::{AddContext, StrContext, StrContextValue};
use winnow::prelude::*;
use winnow::token::literal;

use wf_lang::parse_utils::ident;

use crate::wfg_ast::*;
use crate::wfg_parser::primitives::ws_skip;

use super::attrs::parse_attr_value;

/// VN20：旧的按比例形式（`mode<N%>` + `with(N)`）已移除。
///
/// 文案是静态的：winnow 的 `StrContextValue` 只接受 `&'static str`，而百分比
/// 数值不会被错误渲染带出来；等价值本身也需要规则上下文才能计算。
const VN20_LEGACY_PERCENT: &str = "VN20 旧注入语法已移除：`hit<N%>` 里的 N 是 stream 配额的百分比，实际数量由「配额 × 比例 ÷ 每实体条数」推出，与「数量写在用例里」不能共存。请改写为显式的实体个数与每实体条数，例如 `hit<sip: 500> for RULE STREAM { use(...) x 12 }`；实体个数 ≈ round(配额 × N%) ÷ 每实体条数。";

/// VN20：旧的 `<field> seq { … }` 块（实体字段写在体内）已移除。
const VN20_LEGACY_SEQ_BLOCK: &str = "VN20 旧注入语法已移除：`<field> seq { … }` 块（实体字段写在用例体内）已移除。实体字段写在用例头（`hit<sip: 500>`，可省则从规则推断），步骤直接列在体内：`{ use(...) x N; … }`。";

/// VN20：旧的事件组条数写法 `with(N)` 已改名为 `x N`。
const VN20_LEGACY_WITH: &str = "VN20 旧注入语法已移除：`use(...) with(N)` 已改名为 `use(...) x N`（N = 每个实体在该步骤上的条数）。";

/// VN20：旧的否定步骤 `not(...) within(...)` 已改为 `without(...)`。
const VN20_LEGACY_NOT_STEP: &str = "VN20 旧注入语法已移除：`not(...) within(...)` 已改为 `without(...) [within D]`（不写条数）——它声明的是构造约束：该实体窗口内不得出现匹配的事件。要造“违反”的样本，请把那条事件当成普通 `use(...) x N` 步骤注入。";
pub(crate) fn parse_injection_block(input: &mut &str) -> ModalResult<SyntaxInjectionBlock> {
    ws_skip(input)?;
    cut_err(literal("{"))
        .context(StrContext::Expected(StrContextValue::Description(
            "opening brace for injection block",
        )))
        .parse_next(input)?;
    let mut cases = Vec::new();
    loop {
        ws_skip(input)?;
        if opt(literal("}")).parse_next(input)?.is_some() {
            break;
        }
        cases.push(parse_injection_case(input)?);
    }
    Ok(SyntaxInjectionBlock { cases })
}

fn parse_injection_case(input: &mut &str) -> ModalResult<InjectCase> {
    let mode = alt((
        wf_lang::parse_utils::kw("hit").value(InjectCaseMode::Hit),
        wf_lang::parse_utils::kw("near_miss").value(InjectCaseMode::NearMiss),
        wf_lang::parse_utils::kw("miss").value(InjectCaseMode::Miss),
    ))
    .context(StrContext::Expected(StrContextValue::Description(
        "injection mode (hit, near_miss, miss)",
    )))
    .parse_next(input)?;
    ws_skip(input)?;
    cut_err(literal("<")).parse_next(input)?;
    ws_skip(input)?;

    // 可选实体键：`hit<sip: 500>`；`hit<500>` 首字符是数字，`ident` 失败后整体回退。
    let saved = *input;
    let mut entity_field: Option<String> = None;
    if let Ok(name) = ident(input) {
        ws_skip(input)?;
        if opt(literal(":")).parse_next(input)?.is_some() {
            ws_skip(input)?;
            entity_field = Some(name.to_string());
        } else {
            *input = saved;
        }
    } else {
        *input = saved;
    }

    let n = cut_err(wf_lang::parse_utils::nonneg_integer)
        .context(StrContext::Expected(StrContextValue::Description(
            "entity count (`hit<500>`, or `hit<sip: 500>` with an explicit entity field)",
        )))
        .parse_next(input)? as u64;
    ws_skip(input)?;

    // VN20：旧的按比例形式在语法层就拒绝。检查点放在 `%` 上是因为这里还能
    // 确定「用户写的是百分比」；等价值（`hit<sip: 500>`）需要规则阈值与
    // 每实体条数，属生成期信息，纯语法层给不出，所以文案只给公式与改写形态。
    if opt(literal("%")).parse_next(input)?.is_some() {
        return Err(winnow::error::ErrMode::Cut(
            winnow::error::ContextError::new().add_context(
                input,
                &input.checkpoint(),
                StrContext::Expected(StrContextValue::Description(VN20_LEGACY_PERCENT)),
            ),
        ));
    }

    ws_skip(input)?;
    cut_err(literal(">")).parse_next(input)?;
    parse_explicit_injection_case(input, mode, n, entity_field)
}

/// 新形态体：`for RULE STREAM { use ... x N [spread D] }`
fn parse_explicit_injection_case(
    input: &mut &str,
    mode: InjectCaseMode,
    entity_count: u64,
    entity_field: Option<String>,
) -> ModalResult<InjectCase> {
    ws_skip(input)?;
    cut_err(wf_lang::parse_utils::kw("for"))
        .context(StrContext::Expected(StrContextValue::Description(
            "`for RULE` after `mode<count>` (required in the new syntax)",
        )))
        .parse_next(input)?;
    ws_skip(input)?;
    let target_rule = cut_err(ident)
        .context(StrContext::Expected(StrContextValue::Description(
            "target rule name in injection case",
        )))
        .parse_next(input)?
        .to_string();
    ws_skip(input)?;
    let stream = cut_err(ident)
        .context(StrContext::Expected(StrContextValue::Description(
            "stream name in injection case",
        )))
        .parse_next(input)?
        .to_string();
    ws_skip(input)?;
    cut_err(literal("{")).parse_next(input)?;

    let mut groups = Vec::new();
    let mut withouts = Vec::new();
    let mut joins = Vec::new();
    let mut spread = None;
    let mut recover = None;
    loop {
        ws_skip(input)?;
        if opt(literal("}")).parse_next(input)?.is_some() {
            break;
        }
        // `recover [for DUR] { use(...) x N ... }`：命中后的静默/回落阶段（B8）。
        // 只能用于 `hit`：near_miss/miss 本身就不产生告警，没有 episode 可恢复。
        if opt(wf_lang::parse_utils::kw("recover"))
            .parse_next(input)?
            .is_some()
        {
            if mode != InjectCaseMode::Hit {
                return Err(winnow::error::ErrMode::Cut(
                    winnow::error::ContextError::new().add_context(
                        input,
                        &input.checkpoint(),
                        StrContext::Expected(StrContextValue::Description(
                            "`recover` is only valid for `hit` cases (near_miss/miss never fire, so there is no episode to resolve)",
                        )),
                    ),
                ));
            }
            if recover.is_some() {
                return Err(winnow::error::ErrMode::Cut(
                    winnow::error::ContextError::new().add_context(
                        input,
                        &input.checkpoint(),
                        StrContext::Expected(StrContextValue::Description(
                            "only one `recover` block is allowed per injection case",
                        )),
                    ),
                ));
            }
            recover = Some(parse_recover_block(input)?);
            continue;
        }
        if opt(wf_lang::parse_utils::kw("spread"))
            .parse_next(input)?
            .is_some()
        {
            ws_skip(input)?;
            spread = Some(cut_err(wf_lang::parse_utils::duration_value).parse_next(input)?);
            ws_skip(input)?;
            let _ = opt(literal(";")).parse_next(input)?;
            continue;
        }
        // `join <window> as <key> { use … x N }`（设计 §9 跨流注入）。
        if opt(wf_lang::parse_utils::kw("join"))
            .parse_next(input)?
            .is_some()
        {
            ws_skip(input)?;
            let window = cut_err(ident)
                .context(StrContext::Expected(StrContextValue::Description(
                    "target window name after `join`",
                )))
                .parse_next(input)?
                .to_string();
            ws_skip(input)?;
            cut_err(wf_lang::parse_utils::kw("as"))
                .context(StrContext::Expected(StrContextValue::Description(
                    "`as <right_key_field>` after the join target window",
                )))
                .parse_next(input)?;
            ws_skip(input)?;
            let key_field = cut_err(ident)
                .context(StrContext::Expected(StrContextValue::Description(
                    "right-side join key field name after `as`",
                )))
                .parse_next(input)?
                .to_string();
            ws_skip(input)?;
            cut_err(literal("{")).parse_next(input)?;
            let mut join_groups = Vec::new();
            loop {
                ws_skip(input)?;
                if opt(literal("}")).parse_next(input)?.is_some() {
                    break;
                }
                let _ = opt(wf_lang::parse_utils::kw("then")).parse_next(input)?;
                ws_skip(input)?;
                join_groups.push(parse_use_group(input)?);
            }
            joins.push(JoinStmt {
                window,
                key_field,
                groups: join_groups,
            });
            continue;
        }

        // VN20：旧的 `<field> seq { … }` 块（实体字段写在体内）。放在 `use` 之前
        // 接住，否则用户只会看到笼统的"期望某个块/事件组"。
        {
            let saved = *input;
            if let Ok(name) = ident(input) {
                let _ = name;
                ws_skip(input)?;
                if opt(wf_lang::parse_utils::kw("seq"))
                    .parse_next(input)?
                    .is_some()
                {
                    return Err(winnow::error::ErrMode::Cut(
                        winnow::error::ContextError::new().add_context(
                            input,
                            &input.checkpoint(),
                            StrContext::Expected(StrContextValue::Description(
                                VN20_LEGACY_SEQ_BLOCK,
                            )),
                        ),
                    ));
                }
                *input = saved;
            }
        }
        let _ = opt(wf_lang::parse_utils::kw("then")).parse_next(input)?;
        ws_skip(input)?;
        // `without(preds) [within D]`：构造约束（不注入事件、不占步骤位）。
        if opt(wf_lang::parse_utils::kw("without"))
            .parse_next(input)?
            .is_some()
        {
            ws_skip(input)?;
            cut_err(literal("(")).parse_next(input)?;
            ws_skip(input)?;
            let predicates = cut_err(parse_predicates).parse_next(input)?;
            ws_skip(input)?;
            cut_err(literal(")"))
                .context(StrContext::Expected(StrContextValue::Description(
                    "closing `)` of without(...)",
                )))
                .parse_next(input)?;
            ws_skip(input)?;
            let mut within = None;
            if opt(wf_lang::parse_utils::kw("within"))
                .parse_next(input)?
                .is_some()
            {
                ws_skip(input)?;
                within = Some(cut_err(wf_lang::parse_utils::duration_value).parse_next(input)?);
            }
            ws_skip(input)?;
            let _ = opt(literal(";")).parse_next(input)?;
            withouts.push(WithoutStep { predicates, within });
            continue;
        }
        // VN20：旧的否定步骤。
        if opt(wf_lang::parse_utils::kw("not"))
            .parse_next(input)?
            .is_some()
        {
            return Err(winnow::error::ErrMode::Cut(
                winnow::error::ContextError::new().add_context(
                    input,
                    &input.checkpoint(),
                    StrContext::Expected(StrContextValue::Description(VN20_LEGACY_NOT_STEP)),
                ),
            ));
        }
        groups.push(parse_use_group(input)?);
    }

    Ok(InjectCase {
        mode,
        entity_count,
        entity_field,
        target_rule,
        stream,
        groups,
        joins,
        withouts,
        spread,
        recover,
    })
}

/// `recover [for DUR] { use(...) x N ... }`
fn parse_recover_block(input: &mut &str) -> ModalResult<RecoverBlock> {
    ws_skip(input)?;
    let mut after = None;
    if opt(wf_lang::parse_utils::kw("for"))
        .parse_next(input)?
        .is_some()
    {
        ws_skip(input)?;
        after = Some(cut_err(wf_lang::parse_utils::duration_value).parse_next(input)?);
        ws_skip(input)?;
    }
    cut_err(literal("{"))
        .context(StrContext::Expected(StrContextValue::Description(
            "opening `{` of recover block",
        )))
        .parse_next(input)?;
    let mut groups = Vec::new();
    loop {
        ws_skip(input)?;
        if opt(literal("}")).parse_next(input)?.is_some() {
            break;
        }
        groups.push(parse_use_group(input)?);
    }
    if groups.is_empty() {
        return Err(winnow::error::ErrMode::Cut(
            winnow::error::ContextError::new().add_context(
                input,
                &input.checkpoint(),
                StrContext::Expected(StrContextValue::Description(
                    "at least one `use(...) x N` group inside `recover { ... }`",
                )),
            ),
        ));
    }
    Ok(RecoverBlock { groups, after })
}

/// 一个事件组：`use(...) / use({...}) / use from "file"` + `x N`。
fn parse_use_group(input: &mut &str) -> ModalResult<UseGroup> {
    cut_err(wf_lang::parse_utils::kw("use"))
        .context(StrContext::Expected(StrContextValue::Description(
            "use(...) / use({...}) / use from <file> event group, or without(...) constraint",
        )))
        .parse_next(input)?;
    let source = parse_value_source(input)?;
    ws_skip(input)?;
    // VN20：旧的条数写法 `with(N)`。
    if opt(wf_lang::parse_utils::kw("with"))
        .parse_next(input)?
        .is_some()
    {
        return Err(winnow::error::ErrMode::Cut(
            winnow::error::ContextError::new().add_context(
                input,
                &input.checkpoint(),
                StrContext::Expected(StrContextValue::Description(VN20_LEGACY_WITH)),
            ),
        ));
    }
    cut_err(wf_lang::parse_utils::kw("x"))
        .context(StrContext::Expected(StrContextValue::Description(
            "`x N` (events per entity for this step) after the value source",
        )))
        .parse_next(input)?;
    ws_skip(input)?;
    let count = cut_err(wf_lang::parse_utils::nonneg_integer).parse_next(input)? as u64;
    ws_skip(input)?;
    let _ = opt(literal(";")).parse_next(input)?;
    Ok(UseGroup { count, source })
}

/// 事件字段值的来源：`(preds)` / `({json})` / `from "path"`
pub(super) fn parse_value_source(input: &mut &str) -> ModalResult<ValueSource> {
    ws_skip(input)?;
    if opt(wf_lang::parse_utils::kw("from"))
        .parse_next(input)?
        .is_some()
    {
        ws_skip(input)?;
        let path = cut_err(wf_lang::parse_utils::quoted_string)
            .context(StrContext::Expected(StrContextValue::Description(
                "JSON/NDJSON file path after `from`",
            )))
            .parse_next(input)?;
        return Ok(ValueSource::File(path));
    }
    cut_err(literal("(")).parse_next(input)?;
    ws_skip(input)?;
    let source = if input.starts_with('{') {
        ValueSource::Json(crate::wfg_parser::primitives::json_container(input)?)
    } else {
        ValueSource::Predicates(parse_predicates(input)?)
    };
    ws_skip(input)?;
    cut_err(literal(")")).parse_next(input)?;
    Ok(source)
}

fn parse_predicates(input: &mut &str) -> ModalResult<Vec<FieldPredicate>> {
    let mut predicates = Vec::new();
    predicates.push(parse_predicate(input)?);
    loop {
        ws_skip(input)?;
        if opt(literal(",")).parse_next(input)?.is_some() {
            ws_skip(input)?;
            predicates.push(parse_predicate(input)?);
        } else {
            break;
        }
    }
    Ok(predicates)
}

fn parse_predicate(input: &mut &str) -> ModalResult<FieldPredicate> {
    let field = cut_err(ident)
        .context(StrContext::Expected(StrContextValue::Description(
            "predicate field",
        )))
        .parse_next(input)?
        .to_string();
    ws_skip(input)?;
    cut_err(literal("=")).parse_next(input)?;
    ws_skip(input)?;
    let value = parse_attr_value(input)?;
    Ok(FieldPredicate { field, value })
}
