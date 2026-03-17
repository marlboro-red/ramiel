use serde::{Deserialize, Serialize};

/// Minimal task record from `bd ready --json` / `bd list --json`
#[allow(dead_code)]
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub status: String,
    pub priority: Option<i64>,
    pub issue_type: Option<String>,
    pub owner: Option<String>,
    pub parent: Option<String>,
    pub labels: Option<Vec<String>>,
    pub due: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

/// Enriched task record from `bd show <id> --json` (returned as a 1-element array)
#[allow(dead_code)]
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct TaskDetail {
    pub id: String,
    pub title: String,
    pub status: String,
    pub priority: Option<i64>,
    pub issue_type: Option<String>,
    pub owner: Option<String>,
    pub parent: Option<String>,
    pub labels: Option<Vec<String>>,
    pub description: Option<String>,
    pub design: Option<String>,
    pub notes: Option<String>,
    pub acceptance_criteria: Option<String>,
    /// Dependencies enriched by bd show — each entry has a full task snapshot
    /// plus a `dependency_type` field: "parent-child" or "blocks"
    pub dependencies: Option<Vec<DepTask>>,
}

/// Enriched dependency entry from `bd show`
#[allow(dead_code)]
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct DepTask {
    pub id: String,
    pub title: Option<String>,
    pub status: Option<String>,
    pub priority: Option<i64>,
    pub dependency_type: String,
}

/// Comment from `bd comments <id> --json`
#[allow(dead_code)]
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Comment {
    pub author: Option<String>,
    pub body: String,
    pub created_at: Option<String>,
}

/// One entry in `bd history <id> --json`
#[allow(dead_code)]
#[derive(Deserialize, Debug, Clone)]
pub struct HistoryEntry {
    #[serde(rename = "CommitHash")]
    pub commit_hash: String,
    #[serde(rename = "Committer")]
    pub committer: String,
    #[serde(rename = "CommitDate")]
    pub commit_date: String,
    #[serde(rename = "Issue")]
    pub issue: HistorySnapshot,
}

/// Minimal issue fields needed for diffing history snapshots
#[allow(dead_code)]
#[derive(Deserialize, Debug, Clone, Default)]
pub struct HistorySnapshot {
    pub status: Option<String>,
    pub priority: Option<i64>,
    pub owner: Option<String>,
    pub assignee: Option<String>,
    pub closed_at: Option<String>,
    pub notes: Option<String>,
}

/// A single entry in the unified activity timeline
#[derive(Debug, Clone)]
pub struct TimelineEntry {
    pub timestamp: String,
    pub entry_type: String, // "created", "status_changed", "comment", etc.
    pub actor: Option<String>,
    pub summary: String,
    pub detail: Option<String>,
    pub body: Option<String>, // comment body only
}

/// Stats from `bd status --json`
#[allow(dead_code)]
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct DbStats {
    pub total: u64,
    pub open: u64,
    pub in_progress: u64,
    pub blocked: u64,
    pub closed: u64,
}

/// A snapshot of issue counts for a single date (backlog tracking)
#[allow(dead_code)]
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct DailySnapshot {
    pub date: String, // YYYY-MM-DD
    pub open: u64,
    pub closed: u64,
    pub in_progress: u64,
}

/// Lead time measurement for a single closed issue
#[allow(dead_code)]
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct LeadTimeSample {
    pub issue_id: String,
    pub created_at: String,
    pub closed_at: String,
    pub lead_time_hours: f64,
}

/// Harvested time-series data for velocity analytics
#[allow(dead_code)]
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct VelocityData {
    pub snapshots: Vec<DailySnapshot>,
    pub lead_times: Vec<LeadTimeSample>,
    pub current_stats: DbStats,
    pub epic_progress: Vec<EpicStatus>,
}

/// Computed velocity metrics for TUI display
#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct VelocityMetrics {
    /// Closed issues per week for the last 8 weeks (oldest first)
    pub weekly_throughput: Vec<u64>,
    /// 4-week rolling average throughput
    pub throughput_avg: f64,
    /// Net backlog change over last 4 weeks (created - closed)
    pub backlog_delta: i64,
    /// Mean lead time in hours
    pub avg_lead_time_hours: f64,
    /// P90 lead time in hours
    pub p90_lead_time_hours: f64,
    /// Previous 4-week average lead time (for trend)
    pub prev_avg_lead_time_hours: f64,
    /// Epic burndown: (id, title, progress_pct)
    pub epic_burndown: Vec<(String, String, f64)>,
}

/// Epic progress from `bd epic status --json`
#[allow(dead_code)]
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct EpicStatus {
    pub id: String,
    pub title: String,
    pub total_children: u64,
    pub closed_children: u64,
    pub progress_pct: f64,
}

/// Result of `bd close --suggest-next --json`
#[allow(dead_code)]
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CloseResult {
    pub closed_id: String,
    pub suggested_next: Vec<Task>,
}

/// Parameters for creating a new task
#[allow(dead_code)]
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct CreateParams {
    pub title: String,
    pub issue_type: Option<String>,
    pub priority: Option<u8>,
    pub parent: Option<String>,
    pub labels: Option<Vec<String>>,
    pub description: Option<String>,
    pub assignee: Option<String>,
}

/// Parameters for updating an existing task
#[allow(dead_code)]
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct UpdateParams {
    pub title: Option<String>,
    pub priority: Option<u8>,
    pub status: Option<String>,
    pub issue_type: Option<String>,
    pub parent: Option<String>,
    pub labels: Option<Vec<String>>,
    pub description: Option<String>,
    pub assignee: Option<String>,
    pub notes: Option<String>,
}

/// Filters for `bd list`
#[allow(dead_code)]
#[derive(Debug, Default, Clone)]
pub struct ListFilters {
    pub status: Option<String>,
    pub priority: Option<String>,
    pub assignee: Option<String>,
    pub label: Option<String>,
    pub issue_type: Option<String>,
    pub limit: Option<u32>,
    pub sort: Option<String>,
    pub reverse: bool,
    pub parent: Option<String>,
}

/// A ready task ranked by impact score (critical path engine output).
#[allow(dead_code)]
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct RankedTask {
    pub id: String,
    pub title: String,
    pub status: String,
    pub priority: Option<i64>,
    pub impact_score: f64,
    pub on_critical_path: bool,
}

/// Staleness severity classification.
#[allow(dead_code)]
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StaleSeverity {
    Warning,
    Stale,
    Abandoned,
}

impl StaleSeverity {
    pub fn from_days(days: u32) -> Self {
        if days >= 30 {
            Self::Abandoned
        } else if days >= 14 {
            Self::Stale
        } else {
            Self::Warning
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Warning => "warning",
            Self::Stale => "stale",
            Self::Abandoned => "abandoned",
        }
    }
}

/// A task enriched with staleness information.
#[allow(dead_code)]
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct StaleTask {
    pub id: String,
    pub title: String,
    pub status: String,
    pub priority: Option<i64>,
    pub issue_type: Option<String>,
    pub owner: Option<String>,
    pub staleness_days: u32,
    pub last_activity_date: String,
    pub severity: StaleSeverity,
}

/// Recommended triage action for a stale task.
#[allow(dead_code)]
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TriageAction {
    Close,
    Defer,
    Reassign,
}

impl TriageAction {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Close => "close",
            Self::Defer => "defer",
            Self::Reassign => "reassign",
        }
    }
}

/// An actionable triage suggestion for a stale or neglected task.
#[allow(dead_code)]
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct TriageSuggestion {
    pub task_id: String,
    pub title: String,
    pub action: TriageAction,
    pub reason: String,
    pub staleness_days: u32,
    pub last_activity_date: String,
    pub severity: StaleSeverity,
}

/// Direction for dependency traversal
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Down,
    Up,
    Both,
}

#[allow(dead_code)]
impl Direction {
    pub fn as_str(self) -> &'static str {
        match self {
            Direction::Down => "down",
            Direction::Up => "up",
            Direction::Both => "both",
        }
    }
}
