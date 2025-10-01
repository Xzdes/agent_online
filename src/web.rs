// Онлайн-ветка: безопасное (насколько возможно) извлечение страниц через PowerShell,
// очистка HTML до текста, извлечение код-блоков, простая дистилляция в ToolSpec.
// Добавлено: распознавание русских NL-команд арифметики -> выражение.

use std::process::Command;

use crate::kitchen::{self, ToolSpec};

#[derive(Clone, Debug)]
pub struct Page {
    pub url: String,
    pub body: String,
}

fn allow(url: &str, allowlist: &[String]) -> bool {
    for d in allowlist {
        if url.contains(d) { return true; }
    }
    false
}

/// Получить страницу по HTTPS через PowerShell `Invoke-WebRequest`.
fn web_get_ps(url: &str) -> Option<String> {
    let output = Command::new("powershell")
        .args([
            "-NoProfile", "-Command",
            &format!("try {{ (Invoke-WebRequest -UseBasicParsing -Uri '{}' -TimeoutSec 10).Content }} catch {{ '' }}", url),
        ])
        .output().ok()?;
    if !output.status.success() { return None; }
    let s = String::from_utf8_lossy(&output.stdout).to_string();
    if s.trim().is_empty() { None } else { Some(s) }
}

/// Мини-поиск: DuckDuckGo SERP html (только если разрешён домен).
fn search_duckduckgo_html(query: &str, allowlist: &[String]) -> Vec<String> {
    if !allow("duckduckgo.com", allowlist) { return vec![]; }
    let q = query.replace(' ', "+");
    let url = format!("https://duckduckgo.com/html/?q={}", q);
    let body = match web_get_ps(&url) { Some(b)=>b, None=>return vec![] };
    let mut out = Vec::new();
    let bytes = body.as_bytes();
    let pat = b"href=\"http";
    let mut i = 0usize;
    while i + pat.len() < bytes.len() {
        if &bytes[i..i+pat.len()] == pat {
            let mut j = i + 6;
            while j < bytes.len() && bytes[j] != b'"' { j += 1; }
            if j < bytes.len() {
                let link = &body[i+6..j];
                if allow(link, allowlist) { out.push(link.to_string()); }
                i = j;
            } else { break; }
        }
        i += 1;
    }
    out.truncate(8);
    out
}

// --- Текстовые утилиты ---

fn extract_text(html: &str) -> String {
    let mut s = String::new();
    let mut in_tag = false;
    let mut in_skip = 0; // 1=script, 2=style
    let mut i = 0usize;
    while i < html.len() {
        let ch = html.as_bytes()[i] as char;
        if ch == '<' {
            let tail = html[i..].to_ascii_lowercase();
            if tail.starts_with("<script") { in_skip = 1; }
            if tail.starts_with("</script") { in_skip = 0; }
            if tail.starts_with("<style") { in_skip = 2; }
            if tail.starts_with("</style") { in_skip = 0; }
            in_tag = true;
        } else if ch == '>' { in_tag = false; }
        else if !in_tag && in_skip == 0 { s.push(ch); }
        i += 1;
    }
    s
}

fn extract_code_blocks(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let hlow = html.to_ascii_lowercase();

    // <pre>...</pre>
    let mut i = 0usize;
    while let Some(start) = hlow[i..].find("<pre") {
        let sidx = i + start;
        if let Some(gt) = hlow[sidx..].find('>') {
            let content_start = sidx + gt + 1;
            if let Some(end) = hlow[content_start..].find("</pre>") {
                let eidx = content_start + end;
                out.push(html[content_start..eidx].to_string());
                i = eidx + 6;
                continue;
            }
        }
        break;
    }

    // ```...```
    let mut j = 0usize;
    while let Some(start) = html[j..].find("```") {
        let sidx = j + start + 3;
        if let Some(end) = html[sidx..].find("```") {
            let eidx = sidx + end;
            out.push(html[sidx..eidx].to_string());
            j = eidx + 3;
        } else { break; }
    }
    out
}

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
    let mut i=0;let mut j=0;let mut inter=0;let mut union=0;
    while i<ua.len() && j<ub.len(){ if ua[i]==ub[j]{inter+=1;union+=1;i+=1;j+=1;}
    else if ua[i]<ub[j]{union+=1;i+=1;} else {union+=1;j+=1;}}
    union += ua.len().saturating_sub(i)+ub.len().saturating_sub(j);
    if union==0 {0.0} else {inter as f64/union as f64}
}
fn page_score(goal: &str, page: &Page) -> f64 {
    let text = extract_text(&page.body);
    let codes = extract_code_blocks(&page.body).join("\n");
    let g = tokenize(goal);
    let t = tokenize(&text);
    let c = tokenize(&codes);
    0.5 * jaccard(&g, &t) + 0.5 * jaccard(&g, &c)
}

// --- NL математика: "сложи 2 и 3" -> "2+3" ---

fn contains_any(hay: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| hay.contains(n))
}

fn extract_numbers(s: &str) -> Vec<String> {
    // без regex: собираем числа (включая десятичные)
    let mut nums = Vec::new();
    let mut cur = String::new();
    for ch in s.chars() {
        if ch.is_ascii_digit() || ch == '.' || ch == ',' {
            let c = if ch == ',' { '.' } else { ch };
            cur.push(c);
        } else {
            if !cur.is_empty() {
                nums.push(cur.clone());
                cur.clear();
            }
        }
    }
    if !cur.is_empty() { nums.push(cur); }
    nums
}

/// Публично: если удалось распознать NL-математику, вернуть выражение для калькулятора.
pub fn nl_math_to_expr(goal: &str) -> Option<String> {
    let g = goal.to_ascii_lowercase();
    let nums = extract_numbers(&g);
    if nums.len() < 2 { return None; }

    // Определяем оператор
    let op = if contains_any(&g, &["сложи","прибавь","плюс","+"]) { '+' }
        else if contains_any(&g, &["вычти","минус","−","-"]) { '-' }
        else if contains_any(&g, &["умножь","умножить","×","*","на"]) { '*' }
        else if contains_any(&g, &["подели","раздели","дели","÷","/","на"]) { '/' }
        else { '+' }; // по умолчанию сложение

    // Строим цепочку: a op b op c ...
    let mut expr = String::new();
    for (i, n) in nums.iter().enumerate() {
        if i > 0 { expr.push(op); }
        expr.push_str(n);
    }
    Some(expr)
}

// Публичная точка: собрать несколько страниц по allowlist.
pub fn learn_pages(goal: &str, allowlist: &[String]) -> Vec<Page> {
    let mut urls = search_duckduckgo_html(goal, allowlist);
    if urls.is_empty() {
        let hints = [
            "https://doc.rust-lang.org/book/",
            "https://doc.rust-lang.org/std/",
            "https://developer.mozilla.org/en-US/docs/",
            "https://learn.microsoft.com/en-us/windows/"
        ];
        for h in &hints {
            if allow(h, allowlist) { urls.push(h.to_string()); }
        }
    }
    let mut pages = Vec::new();
    for u in urls {
        if let Some(body) = web_get_ps(&u) {
            pages.push(Page { url: u, body });
        }
        if pages.len() >= 4 { break; }
    }
    pages.sort_by(|a,b| page_score(goal, b).partial_cmp(&page_score(goal, a)).unwrap_or(std::cmp::Ordering::Equal));
    pages
}

// Дистилляция: строим ToolSpec под один из шаблонов кухни.
pub fn distill_to_spec(goal: &str, pages: &[Page]) -> Option<ToolSpec> {
    let gl = goal.to_ascii_lowercase();

    // 0) Если это NL-математика — сразу калькулятор
    if let Some(_expr) = nl_math_to_expr(goal) {
        let name = synth_name(goal, "calc");
        let spec = kitchen::make_spec_math_eval(&name, pages.iter().map(|p| p.url.clone()).collect());
        return Some(spec);
    }

    // 1) Иначе выбираем шаблон по признакам
    let template = if gl.contains("upper") || gl.contains("lower") || gl.contains("замени")
        || gl.contains("reverse") || gl.contains("трим") || gl.contains("trim") {
        "string_transform"
    } else if gl.contains('+') || gl.contains('-') || gl.contains('*') || gl.contains('/') || gl.contains("посчитай") {
        "math_eval"
    } else {
        "keyword_filter"
    };

    let mut provenance: Vec<String> = pages.iter().map(|p| p.url.clone()).collect();

    match template {
        "string_transform" => {
            let mut rules = Vec::new();
            if gl.contains("upper") || gl.contains("заглав") { rules.push("upper"); }
            if gl.contains("lower") || gl.contains("нижн") { rules.push("lower"); }
            if gl.contains("reverse") || gl.contains("реверс") || gl.contains("переверн") { rules.push("reverse"); }
            if gl.contains("trim") || gl.contains("обреж") || gl.contains("пробел") { rules.push("trim"); }
            if gl.contains("замени") { rules.push("replace:  _"); }
            if rules.is_empty() { rules.push("trim"); }
            let name = synth_name(goal, "str");
            return Some(kitchen::make_spec_string_transform(&name, &rules.join(";"), provenance));
        }
        "math_eval" => {
            let name = synth_name(goal, "calc");
            return Some(kitchen::make_spec_math_eval(&name, provenance));
        }
        _ => {
            let mut keys: Vec<String> = tokenize(goal).into_iter().filter(|w| w.len()>2).collect();
            if keys.is_empty() { keys.push("rust".into()); }
            let csv = keys.join(",");
            let name = synth_name(goal, "filter");
            return Some(kitchen::make_spec_keyword_filter(&name, &csv, provenance));
        }
    }
}

fn synth_name(goal: &str, kind: &str) -> String {
    let mut parts: Vec<String> = tokenize(goal).into_iter().take(3).collect();
    if parts.is_empty() { parts.push("tool".into()); }
    format!("gen_{}_{}", kind, parts.join("_"))
}
