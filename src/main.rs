// agent_online: функциональный агент с офлайн-ядром и онлайн-обучением без зависимостей.
// Точка входа CLI. Оболочка I/O + цикл планирования/выполнения.

mod types;
mod planner;
mod executor;
mod registry;
mod kitchen;
mod web;

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;

use types::{Policy, State};

fn ensure_dirs() {
    let _ = fs::create_dir_all("workspace");
    let _ = fs::create_dir_all("generated_tools");
    let _ = fs::create_dir_all("logs");
}

/// Парсинг простейших флагов: --online, --allow=domain1,domain2
fn parse_flags(policy: &mut Policy) {
    let args: Vec<String> = env::args().collect();
    for a in &args {
        if a == "--online" {
            policy.online = true;
        } else if let Some(domains) = a.strip_prefix("--allow=") {
            let list = domains.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            policy.allowlist.extend(list);
        }
    }
}

/// Значения по умолчанию для политики
fn default_policy() -> Policy {
    Policy {
        online: false,
        allowlist: vec![
            // безопасные по умолчанию домены (можешь расширять флагом --allow)
            "doc.rust-lang.org".into(),
            "developer.mozilla.org".into(),
            "learn.microsoft.com".into(),
            "blogs.rust-lang.org".into(),
        ],
        workspace: PathBuf::from("workspace"),
        max_step_seconds: 10,
        max_stdout_bytes: 512 * 1024,
        ask_confirmation: true,
    }
}

fn print_help() {
    println!("Агент (без зависимостей). Команды и примеры:");
    println!("  просто текст                 — агент сам решит, чем выполнить");
    println!("  add_note: текст              — добавить заметку");
    println!("  find_note: запрос            — найти заметки");
    println!("  todo_add: задача             — добавить задачу");
    println!("  todo_list:                   — список задач");
    println!("  finish: ответ                — завершить с ответом");
    println!();
    println!("Онлайн-обучение (включается флагом --online):");
    println!("  если инструментов не хватает — агент попробует найти примеры в сети");
    println!("  allowlist доменов расширяй ключом: --allow=duckduckgo.com,stackoverflow.com");
    println!();
    println!("Горячее:");
    println!("  help — показать подсказку, пустая строка — выход");
}

fn main() {
    ensure_dirs();

    let mut policy = default_policy();
    parse_flags(&mut policy);

    println!("Агент запущен. online: {} | allowlist: {:?}", policy.online, policy.allowlist);
    println!("Рабочая папка: {:?}", policy.workspace);
    println!("Введи цель или 'help'. Пустая строка — выход.");

    let mut state = State::new(policy);

    loop {
        print!("\nцель> ");
        io::stdout().flush().ok();
        let mut buf = String::new();
        if io::stdin().read_line(&mut buf).is_err() {
            println!("Ошибка ввода. Выходим.");
            break;
        }
        let goal = buf.trim().to_string();

        if goal.is_empty() {
            println!("Пока!");
            break;
        }
        if goal.eq_ignore_ascii_case("help") {
            print_help();
            continue;
        }

        // Планировщик решает что делать (вкл. онлайн-синтез при необходимости)
        let decision = planner::decide(&state, &goal);

        // Печатаем краткий трейс решения
        println!("— решение: {}", decision.summary);

        // Выполняем шаги (с превью/подтверждением при необходимости)
        match executor::apply_decision(state.clone(), &decision) {
            Ok(next_state) => {
                state = next_state;
            }
            Err(e) => {
                println!("❌ Ошибка выполнения: {}", e);
            }
        }
    }
}
