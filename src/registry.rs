// Реестр статических инструментов (чистые функции) + вспомогательные утилиты.

use crate::types::{State, StaticTool, ToolResult};

pub fn static_tools() -> &'static [StaticTool] {
    &TOOLS
}

// ===== инструменты =====

fn tool_add_note(state: &State, args: &str) -> ToolResult {
    let mut st = state.clone();
    if !args.trim().is_empty() {
        let mut v = st.memory.notes.clone();
        v.push(args.to_string());
        st.memory.notes = v;
        ToolResult { next_state: st, output: format!("Заметка добавлена: {}", args), stop: false }
    } else {
        ToolResult { next_state: st, output: "Пустая заметка не добавлена.".into(), stop: false }
    }
}

fn tool_find_note(state: &State, args: &str) -> ToolResult {
    let q = args.to_ascii_lowercase();
    let mut found = Vec::new();
    for (i, n) in state.memory.notes.iter().enumerate() {
        if n.to_ascii_lowercase().contains(&q) {
            found.push(format!("[{}] {}", i, n));
        }
    }
    ToolResult {
        next_state: state.clone(),
        output: if found.is_empty() { "Ничего не найдено.".into() } else { format!("Найдено:\n{}", found.join("\n")) },
        stop: false,
    }
}

fn tool_todo_add(state: &State, args: &str) -> ToolResult {
    let mut st = state.clone();
    if !args.trim().is_empty() {
        let mut v = st.memory.todos.clone();
        v.push(args.to_string());
        st.memory.todos = v;
        ToolResult { next_state: st, output: format!("Добавлена задача: {}", args), stop: false }
    } else {
        ToolResult { next_state: st, output: "Пустая задача не добавлена.".into(), stop: false }
    }
}

fn tool_todo_list(state: &State, _args: &str) -> ToolResult {
    if state.memory.todos.is_empty() {
        return ToolResult { next_state: state.clone(), output: "Список задач пуст.".into(), stop: false };
    }
    let mut lines = Vec::new();
    for (i, t) in state.memory.todos.iter().enumerate() {
        lines.push(format!("[{}] {}", i, t));
    }
    ToolResult { next_state: state.clone(), output: format!("Задачи:\n{}", lines.join("\n")), stop: false }
}

fn tool_finish(state: &State, args: &str) -> ToolResult {
    ToolResult { next_state: state.clone(), output: args.to_string(), stop: true }
}

static TOOLS: &[StaticTool] = &[
    StaticTool { name: "add_note", description: "Добавляет заметку в память.", hints: &["заметка","запомни","note"], func: tool_add_note },
    StaticTool { name: "find_note", description: "Ищет заметки по подстроке.", hints: &["найди","поиск","find","note"], func: tool_find_note },
    StaticTool { name: "todo_add", description: "Добавляет задачу в список.", hints: &["todo","задача","task","добавь"], func: tool_todo_add },
    StaticTool { name: "todo_list", description: "Показывает текущие задачи.", hints: &["список","list","todo"], func: tool_todo_list },
    StaticTool { name: "finish", description: "Завершает план и печатает ответ.", hints: &["ответ","итог","закончить"], func: tool_finish },
];
