use serde::Deserialize;

/// Minimal task record from `bd ready --json` / `bd list --json`
#[allow(dead_code)]
#[derive(Deserialize, Debug, Clone)]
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
#[derive(Deserialize, Debug, Clone)]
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
#[derive(Deserialize, Debug, Clone)]
pub struct DepTask {
    pub id: String,
    pub title: Option<String>,
    pub status: Option<String>,
    pub priority: Option<i64>,
    pub dependency_type: String,
}

/// Comment from `bd comments <id> --json`
#[allow(dead_code)]
#[derive(Deserialize, Debug, Clone)]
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
