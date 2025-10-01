// Исполнитель: применяет шаги решения, учитывая таймауты, лимиты stdout и подтверждения.

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::types::{Decision, State, ToolChoice, ToolResult, DynamicTool};

fn confirm(prompt: &str) -> bool {
    print!("{} [y/N]: ", prompt);
    let _ = std::io::stdout().flush();
    let mut buf = String::new();
    if std::io::stdin().read_line(&mut buf).is_err() {
        return false;
    }
    matches!(buf.trim(), "y" | "Y" | "yes" | "YES")
}

// Блокирующее ожидание с таймаутом через цикл try_wait.
// После записи в stdin мы его закрываем, чтобы дочерний процесс получил EOF.
fn run_with_timeout(
    mut cmd: Command,
    stdin_text: &str,
    timeout_sec: u64,
    max_stdout: usize,
) -> Result<String, String> {
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()
        .map_err(|e| format!("spawn error: {}", e))?;

    // --- пишем и закрываем stdin ---
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(stdin_text.as_bytes()).map_err(|e| format!("stdin write: {}", e))?;
        drop(stdin);
    }

    let start = Instant::now();
    let timeout = Duration::from_secs(timeout_sec);

    loop {
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err("timeout".into());
        }
        match child.try_wait() {
            Ok(Some(_status)) => {
                let mut out = String::new();
                if let Some(mut stdout) = child.stdout.take() {
                    let mut buf = Vec::new();
                    stdout.read_to_end(&mut buf).map_err(|e| format!("read stdout: {}", e))?;
                    out = String::from_utf8_lossy(&buf).to_string();
                }
                if out.len() > max_stdout {
                    out.truncate(max_stdout);
                    out.push_str("\n... [truncated]");
                }
                return Ok(out);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(30)),
            Err(e) => return Err(format!("wait error: {}", e)),
        }
    }
}

// Добавить динамический инструмент в память, если его там ещё нет
fn ensure_dynamic_registered(state: &mut State, dt: &DynamicTool) {
    let exists = state.memory.dynamic_tools.iter().any(|x| x.name == dt.name);
    if !exists {
        let mut v = state.memory.dynamic_tools.clone();
        v.push(dt.clone());
        state.memory.dynamic_tools = v;
    }
}

pub fn apply_decision(mut state: State, decision: &Decision) -> Result<State, String> {
    if decision.ask_confirmation && !decision.steps.is_empty() {
        if !confirm(&format!("Применить {} шаг(ов)?", decision.steps.len())) {
            return Ok(state);
        }
    }

    for (i, step) in decision.steps.iter().enumerate() {
        println!("— шаг {}:", i + 1);
        match &step.tool {
            ToolChoice::Static(st) => {
                let res: ToolResult = (st.func)(&state, &step.args);
                println!("{}", res.output);
                state = res.next_state;
                if res.stop { break; }
            }
            ToolChoice::Dynamic(dt) => {
                // регистрируем, чтобы в следующем запуске агент уже "знал" про инструмент
                ensure_dynamic_registered(&mut state, dt);

                let mut cmd = Command::new(&dt.exec_path);
                cmd.current_dir(&state.policy.workspace);
                let out = run_with_timeout(
                    cmd,
                    &step.args,
                    state.policy.max_step_seconds,
                    state.policy.max_stdout_bytes,
                );
                match out {
                    Ok(text) => println!("{}", text.trim_end()),
                    Err(e) => {
                        println!("ошибка: {}", e);
                        return Err(e);
                    }
                }
            }
        }
    }

    Ok(state)
}
