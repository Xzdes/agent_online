// Общие типы данных: State, Policy, Tool, Decision, Step и т.п.

use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Memory {
    pub notes: Vec<String>,
    pub todos: Vec<String>,
    pub dynamic_tools: Vec<DynamicTool>,
}

#[derive(Clone, Debug)]
pub struct Policy {
    pub online: bool,
    pub allowlist: Vec<String>,
    pub workspace: PathBuf,
    pub max_step_seconds: u64,
    pub max_stdout_bytes: usize,
    pub ask_confirmation: bool,
}

#[derive(Clone, Debug)]
pub struct State {
    pub memory: Memory,
    pub policy: Policy,
}

impl State {
    pub fn new(policy: Policy) -> Self {
        Self {
            memory: Memory {
                notes: vec![],
                todos: vec![],
                dynamic_tools: vec![],
            },
            policy,
        }
    }
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct DynamicTool {
    pub name: String,
    pub description: String,
    pub exec_path: String,
    pub hints: Vec<String>,
    pub provenance: Vec<String>, // источники (URL) для прозрачности
}

#[derive(Clone, Copy, Debug)]
pub struct StaticTool {
    pub name: &'static str,
    pub description: &'static str,
    pub hints: &'static [&'static str],
    pub func: fn(&State, &str) -> ToolResult,
}

#[derive(Clone, Debug)]
pub enum ToolChoice {
    Static(StaticTool),
    Dynamic(DynamicTool),
}

#[derive(Clone, Debug)]
pub struct ToolResult {
    pub next_state: State,
    pub output: String,
    pub stop: bool,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct Step {
    pub tool: ToolChoice,
    pub args: String,
    pub dry_run: bool,
}

#[derive(Clone, Debug)]
pub struct Decision {
    pub steps: Vec<Step>,
    pub ask_confirmation: bool,
    pub summary: String,
}
