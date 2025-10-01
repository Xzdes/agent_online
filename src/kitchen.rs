// "Кухня шаблонов": выбор шаблона, подстановка параметров, компиляция rustc и публикация.
// Исправлено: keyword_filter теперь тестируется на ПЕРВОМ needle из needles_csv.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::types::{DynamicTool, State};

#[derive(Clone, Debug)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub template: String,
    pub hints: Vec<String>,
    pub params: Vec<(String, String)>,
    pub provenance: Vec<String>,
    pub tests: Vec<(String, String)>,
}

fn tools_root() -> PathBuf { PathBuf::from("generated_tools") }
fn tool_src_path(name: &str) -> PathBuf { tools_root().join(format!("{}.rs", name)) }
fn tool_bin_path(name: &str) -> PathBuf { tools_root().join(name) }
fn tool_bin_path_full_string(name: &str) -> String {
    #[cfg(target_os = "windows")] { format!("{}.exe", tool_bin_path(name).to_string_lossy()) }
    #[cfg(not(target_os = "windows"))] { tool_bin_path(name).to_string_lossy().to_string() }
}
fn write_file(path: &Path, content: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() { fs::create_dir_all(parent)?; }
    fs::write(path, content)
}
fn compile_tool(src: &Path, out: &Path) -> io::Result<String> {
    #[cfg(target_os = "windows")] let out_str = format!("{}.exe", out.to_string_lossy());
    #[cfg(not(target_os = "windows"))] let out_str = out.to_string_lossy().to_string();
    let status = Command::new("rustc").arg("-O").arg(src.to_string_lossy().to_string()).arg("-o").arg(&out_str).status()?;
    if !status.success() { return Err(io::Error::new(io::ErrorKind::Other, "rustc failed")); }
    Ok(out_str)
}
fn run_exec(exec_path: &str, input: &str) -> io::Result<String> {
    let mut child = Command::new(exec_path).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    if let Some(stdin) = child.stdin.as_mut() { use std::io::Write; stdin.write_all(input.as_bytes())?; }
    let out = child.wait_with_output()?;
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

// ==== шаблоны ====

const TEMPLATE_STRING_TRANSFORM: &str = r#"
use std::io::{self, Read};
fn main() {
    const RULES: &str = "{{RULES}}";
    let mut input = String::new();
    io::stdin().read_to_string(&mut input).unwrap();
    let mut s = input.trim_end_matches(&['\n','\r'][..]).to_string();
    for rule in RULES.split(';') {
        let r = rule.trim();
        if r.is_empty() { continue; }
        if r == "upper" { s = s.to_uppercase(); }
        else if r == "lower" { s = s.to_lowercase(); }
        else if r == "reverse" { s = s.chars().rev().collect(); }
        else if r == "trim" { s = s.trim().to_string(); }
        else if let Some(rest) = r.strip_prefix("replace:") {
            if let Some((a,b)) = rest.split_once(' ') { let a=a.trim(); let b=b.trim(); s = s.replace(a,b); }
        }
    }
    print!("{}", s);
}
"#;

const TEMPLATE_MATH_EVAL: &str = r#"
use std::io::{self, Read};
#[derive(Clone, Debug)]
enum Tok{Num(f64),Op(char)}
fn tokenize_math(s:&str)->Vec<Tok>{let mut o=Vec::new();let mut c=String::new();
let mut push=|b:&mut String,o:&mut Vec<Tok>|{if !b.is_empty(){if let Ok(v)=b.parse::<f64>(){o.push(Tok::Num(v));} b.clear();}};
for ch in s.chars(){if ch.is_ascii_digit()||ch=='.'{c.push(ch);}else if "+-*/".contains(ch){push(&mut c,&mut o);o.push(Tok::Op(ch));}}
push(&mut c,&mut o);o}
fn eval_ltr(t:&[Tok])->Result<f64,&'static str>{if t.is_empty(){return Err("empty");}
let mut it=t.iter();let mut acc=match it.next(){Some(Tok::Num(v))=>*v,_=>return Err("num first")};
while let (Some(Tok::Op(op)),Some(Tok::Num(v)))=(it.next(),it.next()){match *op{'+'=>acc+=*v,'-'=>acc-=*v,'*'=>acc*=*v,'/'=>acc/=*v,_=>return Err("op")}} Ok(acc)}
fn main(){let mut s=String::new();io::stdin().read_to_string(&mut s).unwrap();
let s=s.replace('×',"*").replace('÷',"/");
match eval_ltr(&tokenize_math(&s)){Ok(v)=>print!("{}",v),Err(e)=>print!("error:{}",e)}}
"#;

const TEMPLATE_KEYWORD_FILTER: &str = r#"
use std::io::{self, Read};
fn main() {
    const NEEDLES: &str = "{{NEEDLES}}";
    let mut buf=String::new(); io::stdin().read_to_string(&mut buf).unwrap();
    let needles: Vec<String> = NEEDLES.split(',').map(|x| x.trim().to_ascii_lowercase()).filter(|x| !x.is_empty()).collect();
    let mut out = Vec::new();
    for line in buf.lines() {
        let l = line.to_ascii_lowercase();
        if needles.iter().any(|n| l.contains(n)) { out.push(line.to_string()); }
    }
    print!("{}", out.join("\n"));
}
"#;

pub fn choose_template(template_name: &str) -> &'static str {
    match template_name {
        "string_transform" => TEMPLATE_STRING_TRANSFORM,
        "math_eval" => TEMPLATE_MATH_EVAL,
        "keyword_filter" => TEMPLATE_KEYWORD_FILTER,
        _ => TEMPLATE_STRING_TRANSFORM,
    }
}

// превью для корректного автотеста string_transform
fn preview_string_transform(rules_csv: &str, input: &str) -> String {
    let mut s = input.to_string();
    for r in rules_csv.split(';') {
        let r = r.trim();
        if r.is_empty() { continue; }
        if r == "upper" { s = s.to_uppercase(); }
        else if r == "lower" { s = s.to_lowercase(); }
        else if r == "reverse" { s = s.chars().rev().collect(); }
        else if r == "trim" { s = s.trim().to_string(); }
        else if let Some(rest) = r.strip_prefix("replace:") {
            if let Some((a,b)) = rest.split_once(' ') { let a=a.trim(); let b=b.trim(); s = s.replace(a,b); }
        }
    }
    s
}

// проверить готовый бинарь
pub fn existing_dynamic_for_spec(spec: &ToolSpec) -> Option<DynamicTool> {
    let exec_path = tool_bin_path_full_string(&spec.name);
    if std::path::Path::new(&exec_path).exists() {
        return Some(DynamicTool {
            name: spec.name.clone(),
            description: spec.description.clone(),
            exec_path,
            hints: spec.hints.clone(),
            provenance: spec.provenance.clone(),
        });
    }
    None
}

pub fn synthesize_and_publish(_state: &State, spec: &ToolSpec) -> Option<DynamicTool> {
    let mut src = choose_template(&spec.template).to_string();
    for (k, v) in &spec.params {
        src = src.replace(&format!("{{{{{}}}}}", k), v);
    }
    let src_path = tool_src_path(&spec.name);
    if write_file(&src_path, &src).is_err() { return None; }
    let bin_path = tool_bin_path(&spec.name);
    let out = compile_tool(&src_path, &bin_path).ok()?;

    for (input, want_sub) in &spec.tests {
        let expected = if spec.template == "string_transform" {
            let mut rules = "";
            for (k, v) in &spec.params { if k == "RULES" { rules = v; break; } }
            let preview = preview_string_transform(rules, input);
            if want_sub.is_empty() { preview.clone() } else { want_sub.clone() }
        } else { want_sub.clone() };
        let res = run_exec(&out, input).ok()?;
        if !res.contains(&expected) {
            eprintln!("autotest failed: want like '{}', got '{}'", expected, res.trim());
            return None;
        }
    }

    Some(DynamicTool {
        name: spec.name.clone(),
        description: spec.description.clone(),
        exec_path: out.clone(),
        hints: spec.hints.clone(),
        provenance: spec.provenance.clone(),
    })
}

pub fn make_spec_string_transform(name: &str, rules: &str, provenance: Vec<String>) -> ToolSpec {
    let preview = preview_string_transform(rules, "hello");
    ToolSpec {
        name: name.to_string(),
        description: "Трансформации строк (upper/lower/replace/trim)".into(),
        template: "string_transform".into(),
        hints: vec!["string".into(),"text".into(),"текст".into()],
        params: vec![("RULES".into(), rules.into())],
        provenance,
        tests: vec![("hello".into(), preview)],
    }
}

pub fn make_spec_math_eval(name: &str, provenance: Vec<String>) -> ToolSpec {
    ToolSpec {
        name: name.to_string(),
        description: "Вычисляет арифметическое выражение слева-направо".into(),
        template: "math_eval".into(),
        hints: vec!["math".into(),"calc".into(),"посчитай".into()],
        params: vec![],
        provenance,
        tests: vec![("2+2".into(),"4".into())],
    }
}

pub fn make_spec_keyword_filter(name: &str, needles_csv: &str, provenance: Vec<String>) -> ToolSpec {
    // первый needle для автотеста
    let first = needles_csv.split(',').map(|s| s.trim()).find(|s| !s.is_empty()).unwrap_or("rust");
    ToolSpec {
        name: name.to_string(),
        description: "Фильтрует строки по ключам (оставляет подходящие)".into(),
        template: "keyword_filter".into(),
        hints: vec!["filter".into(),"grep".into(),"поиск".into()],
        params: vec![("NEEDLES".into(), needles_csv.into())],
        provenance,
        tests: vec![
            (format!("{}\npython\nml", first), first.to_string()),
        ],
    }
}
