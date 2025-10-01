// Планировщик: токенизация, скоринг, порог "не хватает навыка", переиспользование и синтез из Интернета.
// NL-математика -> правильные аргументы для calc.
// keyword_filter -> подаём в stdin заметки (notes), а не исходную команду.

use crate::kitchen;
use crate::registry::static_tools;
use crate::types::{Decision, DynamicTool, State, Step, ToolChoice, StaticTool};
use crate::web;

fn tokenize(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            cur.push(ch.to_ascii_lowercase());
        } else if !cur.is_empty() {
            out.push(cur.clone());
            cur.clear();
        }
    }
    if !cur.is_empty() { out.push(cur); }
    out
}
fn unique(mut v: Vec<String>) -> Vec<String> { v.sort(); v.dedup(); v }
fn jaccard(a: &[String], b: &[String]) -> f64 {
    let ua = unique(a.to_vec()); let ub = unique(b.to_vec());
    let mut i=0; let mut j=0; let mut inter=0; let mut union=0;
    while i<ua.len() && j<ub.len(){ if ua[i]==ub[j]{inter+=1;union+=1;i+=1;j+=1;}
    else if ua[i]<ub[j]{union+=1;i+=1;} else {union+=1;j+=1;} }
    union += ua.len().saturating_sub(i)+ub.len().saturating_sub(j);
    if union==0 {0.0} else {inter as f64/union as f64}
}
fn score_static_tool(goal: &str, t: &StaticTool) -> f64 {
    let g = tokenize(goal);
    let d = tokenize(t.description);
    let mut hs = Vec::new();
    for &h in t.hints { hs.extend(tokenize(h)); }
    0.4 * jaccard(&g, &d) + 0.6 * jaccard(&g, &hs)
}
fn parse_explicit_call(text: &str) -> Option<(String, String)> {
    if let Some((l, r)) = text.split_once(':') {
        let name = l.trim().to_string();
        let args = r.trim().to_string();
        if !name.is_empty() { return Some((name, args)); }
    }
    None
}
fn extract_args(goal: &str, chosen_name: &str) -> String {
    if let Some((name, args)) = parse_explicit_call(goal) {
        if name == chosen_name { return args; }
    }
    goal.to_string()
}
fn pick_best_static(goal: &str) -> StaticTool {
    let mut best: Option<(StaticTool, f64)> = None;
    for st in static_tools() {
        let s = score_static_tool(goal, st);
        if best.is_none() || s > best.as_ref().unwrap().1 { best = Some((*st, s)); }
    }
    best.unwrap().0
}
fn should_try_online(best_score: f64, goal: &str) -> bool {
    let g = goal.to_ascii_lowercase();
    let looks_like_programming = g.contains("переимен") || g.contains("замени")
        || g.contains("filter") || g.contains("csv") || g.contains("transform")
        || g.contains("parse") || g.contains("grep") || g.contains("посчитай")
        || g.contains("вычисли") || g.contains("формат")
        || g.contains("сложи") || g.contains("прибавь") || g.contains("умнож") || g.contains("подели") || g.contains("раздели") || g.contains("минус") || g.contains("плюс");
    best_score < 0.2 || looks_like_programming
}

// Попытка получить динамический инструмент: сначала смотрим существующий бинарь, потом синтезируем.
// Возвращаем также "args", которые следует подать на stdin инструмента.
fn try_get_dynamic_tool(state: &State, goal: &str) -> Option<(DynamicTool, String, String)> {
    if !state.policy.online { return None; }

    // 1) Страницы + первичная спецификация
    let pages = web::learn_pages(goal, &state.policy.allowlist);
    let spec = web::distill_to_spec(goal, &pages)?;

    // 2) Предложенные args для stdin инструмента
    let suggested_args = if spec.template == "math_eval" {
        if let Some(expr) = web::nl_math_to_expr(goal) { expr } else { goal.to_string() }
    } else if spec.template == "keyword_filter" {
        // Вместо эха исходной строки — подадим заметки, чтобы фильтр реально что-то отфильтровал
        if state.memory.notes.is_empty() {
            "rust\nai\nml\nhello world".to_string()
        } else {
            state.memory.notes.join("\n")
        }
    } else {
        goal.to_string()
    };

    // 3) Переиспользование или синтез
    if let Some(existing) = kitchen::existing_dynamic_for_spec(&spec) {
        return Some((existing, suggested_args, format!("нашёл существующий инструмент '{}'", spec.name)));
    }
    if let Some(new_dyn) = kitchen::synthesize_and_publish(state, &spec) {
        return Some((new_dyn, suggested_args, format!("онлайн-синтезировал инструмент '{}'", spec.name)));
    }
    None
}

pub fn decide(state: &State, goal: &str) -> Decision {
    // Явный вызов?
    if let Some((name, _)) = parse_explicit_call(goal) {
        if let Some(dt) = state.memory.dynamic_tools.iter().find(|t| t.name == name) {
            return Decision {
                steps: vec![Step { tool: ToolChoice::Dynamic(dt.clone()), args: extract_args(goal, &name), dry_run: false }],
                ask_confirmation: state.policy.ask_confirmation,
                summary: format!("явный вызов динамического инструмента '{}'", name),
            };
        }
        if let Some(st) = crate::registry::static_tools().iter().find(|t| t.name == name) {
            return Decision {
                steps: vec![Step { tool: ToolChoice::Static(*st), args: extract_args(goal, &name), dry_run: false }],
                ask_confirmation: false,
                summary: format!("явный вызов статического инструмента '{}'", name),
            };
        }
    }

    // Лучший статический
    let best = pick_best_static(goal);
    let best_score = score_static_tool(goal, &best);

    // Дефицит навыка → динамический (из сети или готовый)
    if should_try_online(best_score, goal) {
        if let Some((dyn_tool, args, msg)) = try_get_dynamic_tool(state, goal) {
            return Decision {
                steps: vec![Step { tool: ToolChoice::Dynamic(dyn_tool), args, dry_run: false }],
                ask_confirmation: state.policy.ask_confirmation,
                summary: msg,
            };
        }
    }

    // Фоллбек — статический
    Decision {
        steps: vec![Step { tool: ToolChoice::Static(best), args: extract_args(goal, best.name), dry_run: false }],
        ask_confirmation: false,
        summary: format!("выбрал статический инструмент '{}'", best.name),
    }
}
