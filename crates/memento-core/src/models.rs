use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Work,
    Rest,
    LongRest,
}
impl Phase {
    pub fn as_str(&self) -> &'static str {
        match self {
            Phase::Work => "work",
            Phase::Rest => "rest",
            Phase::LongRest => "long_rest",
        }
    }
    pub fn parse(s: &str) -> Phase {
        match s {
            "rest" => Phase::Rest,
            "long_rest" => Phase::LongRest,
            _ => Phase::Work,
        }
    }
    pub fn is_break(&self) -> bool {
        !matches!(self, Phase::Work)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerStatus {
    Idle,
    Running,
    Paused,
}
impl TimerStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            TimerStatus::Idle => "idle",
            TimerStatus::Running => "running",
            TimerStatus::Paused => "paused",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "running" => TimerStatus::Running,
            "paused" => TimerStatus::Paused,
            _ => TimerStatus::Idle,
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TimerState {
    pub status: TimerStatus,
    pub phase: Phase,
    pub task_id: Option<i64>,
    pub session_id: Option<i64>,
    pub preset_id: Option<i64>,
    pub planned_ms: i64,
    /// Time accumulated before the current run segment.
    pub elapsed_ms: i64,
    pub run_started_at: Option<i64>,
    pub cycle_count: i64,
    pub work_ms: i64,
    pub rest_ms: i64,
    pub long_rest_ms: i64,
    pub sessions_before_long: i64,
}
impl TimerState {
    pub fn elapsed_at(&self, now: i64) -> i64 {
        let live = match (self.status, self.run_started_at) {
            (TimerStatus::Running, Some(s)) => (now - s).max(0),
            _ => 0,
        };
        self.elapsed_ms + live
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: i64,
    pub title: String,
    pub description: String,
    pub project_id: Option<i64>,
    pub project_name: Option<String>,
    pub preset_id: Option<i64>,
    pub priority: i64,
    pub estimated_pomodoros: Option<i64>,
    pub scheduled_at: Option<i64>,
    pub due_at: Option<i64>,
    pub status: String,
    pub created_at: i64,
    pub completed_at: Option<i64>,
    pub tags: Vec<String>,
    /// Recorded work time as of the last pause/stop (excludes a currently running segment).
    pub spent_ms: i64,
    pub completed_pomodoros: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskInput {
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub project_id: Option<i64>,
    pub preset_id: Option<i64>,
    #[serde(default)]
    pub priority: i64,
    pub estimated_pomodoros: Option<i64>,
    pub scheduled_at: Option<i64>,
    pub due_at: Option<i64>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub color: String,
    pub total_ms: i64,
    pub open_tasks: i64,
    pub done_tasks: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInput {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub id: i64,
    pub name: String,
    pub work_min: i64,
    pub rest_min: i64,
    /// 0 = no long break
    pub long_rest_min: i64,
    pub sessions_before_long: i64,
    pub builtin: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetInput {
    pub name: String,
    pub work_min: i64,
    pub rest_min: i64,
    #[serde(default)]
    pub long_rest_min: i64,
    #[serde(default = "four")]
    pub sessions_before_long: i64,
}
fn four() -> i64 {
    4
}
