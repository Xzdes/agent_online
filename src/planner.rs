// Планировщик: токенизация, скоринг, порог "не хватает навыка", переиспользование и синтез из интернета.

use crate::kitchen;
use crate::registry::static_tools;
use crate::types::{
    Decision, DynamicTool, State, Step, ToolChoice, StaticTool
};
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

fn unique(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v.dedup();
    v
}

fn jaccard(a: &[String], b: &[String]) -> f64 {
    let ua = unique(a.to_vec());
    let ub = unique(b.to_vec());
    let mut i = 0usize; let mut j = 0usize;
    let mut inter = 0usize; let mut union = 0usize;
    while i < ua.len() && j < ub.len() {
        if ua[i] == ub[j] { inter+=1; union+=1; i+=1; j+=1; }
        else if ua[i] < ub[j] { union+=1; i+=1; }
        else { union+=1; j+=1; }
    }
    union += ua.len().saturating_sub(i) + ub.len().saturating_sub(j);
    if union == 0 { 0.0 } else { inter as f64 / union as f64 }
}

fn score_static_tool(goal: &str, t: &StaticTool) -> f64 {
    let g = tokenize(goal);
    let d = tokenize(t.description);
    let mut hs = Vec::new();
    for &h in t.hints {
        hs.extend(tokenize(h));
    }
    let s_desc = jaccard(&g, &d);
    let s_hint = jaccard(&g, &hs);
    0.4 * s_desc + 0.6 * s_hint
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
        if best.is_none() || s > best.as_ref().unwrap().1 {
            best = Some((*st, s));
        }
    }
    best.unwrap().0
}

fn should_try_online(best_score: f64, goal: &str) -> bool {
    let g = goal.to_ascii_lowercase();
    let looks_like_programming = g.contains("переимен") || g.contains("замени")
        || g.contains("filter") || g.contains("csv") || g.contains("transform")
        || g.contains("parse") || g.contains("grep") || g.contains("посчитай")
        || g.contains("вычисли") || g.contains("формат");
    best_score < 0.2 || looks_like_programming
}

// Попытка получить динамический инструмент: сначала проверяем существующий бинарь, потом синтезируем.
fn try_get_dynamic_tool(state: &State, goal: &str) -> Option<(DynamicTool, String)> {
    if !state.policy.online { return None; }

    // 1) Получаем страницы (allowlist) и строим спецификацию инструмента
    let pages = web::learn_pages(goal, &state.policy.allowlist);
    let spec_opt = web::distill_to_spec(goal, &pages)?;

    // 2) Если бинарь уже есть — используем его
    if let Some(existing) = kitchen::existing_dynamic_for_spec(&spec_opt) {
        return Some((existing, format!("нашёл существующий инструмент '{}'", spec_opt.name)));
    }

    // 3) Иначе синтезируем заново
    if let Some(new_dyn) = kitchen::synthesize_and_publish(state, &spec_opt) {
        return Some((new_dyn, format!("онлайн-синтезировал инструмент '{}'", spec_opt.name)));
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

    // Выбираем лучший статический
    let best = pick_best_static(goal);
    let best_score = score_static_tool(goal, &best);

    // Если «не хватает навыка» — сначала попробуем найти/синтезировать динамический
    if should_try_online(best_score, goal) {
        if let Some((dyn_tool, msg)) = try_get_dynamic_tool(state, goal) {
            return Decision {
                steps: vec![Step { tool: ToolChoice::Dynamic(dyn_tool), args: extract_args(goal, "ignored"), dry_run: false }],
                ask_confirmation: state.policy.ask_confirmation,
                summary: msg,
            };
        }
    }

    // Иначе — статический инструмент
    Decision {
        steps: vec![Step { tool: ToolChoice::Static(best), args: extract_args(goal, best.name), dry_run: false }],
        ask_confirmation: false,
        summary: format!("выбрал статический инструмент '{}'", best.name),
    }
}
