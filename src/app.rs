use std::collections::{HashMap, HashSet};
use std::time::Instant;
use tokio::sync::mpsc;
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::models::{
    Comment, EpicStatus, HistoryEntry, StaleTask, Task, TaskDetail, TimelineEntry,
    TriageSuggestion, VelocityData, VelocityMetrics,
};

pub const ISSUE_TYPES: &[&str] = &["task", "bug", "feature", "chore", "epic", "decision"];
pub const PRIORITIES: &[&str] = &["P0", "P1", "P2", "P3", "P4"];
pub const DEFAULT_PRIORITY_IDX: usize = 2;
pub const STATUS_VALUES: &[&str] = &["open", "in_progress", "blocked", "deferred", "closed"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Focus {
    List,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppMode {
    Browsing,
    Creating,
    Editing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewMode {
    Detail,
    Graph,
    Comments,
    Timeline,
    Velocity,
}

#[derive(Debug, Clone, PartialEq, Eq, Copy, Hash)]
pub enum ViewFilter {
    Ready,
    InProgress,
    Blocked,
    All,
    Stale,
}

impl ViewFilter {
    pub fn next(self) -> Self {
        match self {
            Self::Ready => Self::InProgress,
            Self::InProgress => Self::Blocked,
            Self::Blocked => Self::All,
            Self::All => Self::Stale,
            Self::Stale => Self::Ready,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ready => "READY",
            Self::InProgress => "PROG",
            Self::Blocked => "BLOCKED",
            Self::All => "ALL",
            Self::Stale => "STALE",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Ready => 0,
            Self::InProgress => 1,
            Self::Blocked => 2,
            Self::All => 3,
            Self::Stale => 4,
        }
    }
}

const FILTER_COUNT: usize = 5;
const ALL_FILTERS: [ViewFilter; FILTER_COUNT] = [
    ViewFilter::Ready,
    ViewFilter::InProgress,
    ViewFilter::Blocked,
    ViewFilter::All,
    ViewFilter::Stale,
];

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum SortField {
    Priority,
    Impact,
    Created,
    Updated,
    Title,
    Id,
}

impl SortField {
    pub fn next(self) -> Self {
        match self {
            Self::Priority => Self::Impact,
            Self::Impact => Self::Created,
            Self::Created => Self::Updated,
            Self::Updated => Self::Title,
            Self::Title => Self::Id,
            Self::Id => Self::Priority,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Priority => "PRI",
            Self::Impact => "IMP",
            Self::Created => "CRE",
            Self::Updated => "UPD",
            Self::Title => "TTL",
            Self::Id => "ID",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum PriorityFilter {
    Exact(u8),
    Range(u8, u8),
}

impl PriorityFilter {
    pub fn label(self) -> String {
        match self {
            Self::Exact(p) => format!("P{}", p),
            Self::Range(_lo, hi) => format!("≤P{}", hi),
        }
    }

    /// Returns next filter, or None to reset back to "all".
    pub fn next(self) -> Option<Self> {
        match self {
            Self::Exact(0) => Some(Self::Exact(1)),
            Self::Exact(1) => Some(Self::Exact(2)),
            Self::Exact(2) => Some(Self::Exact(3)),
            Self::Exact(3) => Some(Self::Exact(4)),
            Self::Exact(4) => Some(Self::Range(0, 1)),
            Self::Range(0, 1) => Some(Self::Range(0, 2)),
            _ => None,
        }
    }

    pub fn matches(self, priority: Option<i64>) -> bool {
        match (self, priority) {
            (Self::Exact(p), Some(task_p)) => task_p == p as i64,
            (Self::Range(lo, hi), Some(task_p)) => {
                task_p >= lo as i64 && task_p <= hi as i64
            }
            _ => false,
        }
    }
}

pub const TYPE_CYCLE: &[Option<&str>] = &[
    None,
    Some("bug"),
    Some("task"),
    Some("feature"),
    Some("epic"),
    Some("chore"),
    Some("decision"),
];

// ── Filter presets (bdview-cb9) ───────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterPreset {
    pub name: String,
    /// "ready", "in_progress", "blocked", "all"
    pub status_filter: String,
    /// None = all; "0", "1", "2", "3", "4", "0-1", "0-2"
    pub priority_filter: Option<String>,
    pub type_filter: Option<String>,
    pub my_tasks: bool,
    pub overdue_only: bool,
    /// "priority", "created", "updated", "title", "id"
    pub sort_field: String,
    pub sort_ascending: bool,
    pub search: Option<String>,
}

/// Transient state while the user is typing a preset name to save.
pub struct PresetInput {
    pub name: String,
    /// True when the name already exists and we're asking "overwrite? [y/n]"
    pub overwrite_confirm: bool,
}

// ── Label management types ────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabelInputMode {
    Add,          // L: add label to current task
    RemoveSelect, // Ctrl+L: select label to remove from current task
    Filter,       // #: filter task list by label
}

#[derive(Debug, Clone)]
pub struct LabelInput {
    pub mode: LabelInputMode,
    pub text: String,
    pub suggestions: Vec<String>,
    pub suggestion_idx: usize,
}

// ── Create form types ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreateField {
    Title,
    IssueType,
    Priority,
    Parent,
    Labels,
    Description,
}

impl CreateField {
    pub fn next(&self) -> Self {
        match self {
            Self::Title => Self::IssueType,
            Self::IssueType => Self::Priority,
            Self::Priority => Self::Parent,
            Self::Parent => Self::Labels,
            Self::Labels => Self::Description,
            Self::Description => Self::Title,
        }
    }

    pub fn prev(&self) -> Self {
        match self {
            Self::Title => Self::Description,
            Self::IssueType => Self::Title,
            Self::Priority => Self::IssueType,
            Self::Parent => Self::Priority,
            Self::Labels => Self::Parent,
            Self::Description => Self::Labels,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CreateForm {
    pub title: String,
    pub title_cursor: usize,
    pub issue_type_idx: usize,
    pub priority_idx: usize,
    pub parent: String,
    pub parent_cursor: usize,
    pub labels: String,
    pub labels_cursor: usize,
    pub description: String,
    pub desc_cursor: usize,
    pub focused_field: CreateField,
    pub error: Option<String>,
    pub submitting: bool,
}

impl CreateForm {
    pub fn new(parent: Option<String>) -> Self {
        let parent_str = parent.unwrap_or_default();
        let parent_cursor = parent_str.chars().count();
        Self {
            title: String::new(),
            title_cursor: 0,
            issue_type_idx: 0,
            priority_idx: DEFAULT_PRIORITY_IDX,
            parent: parent_str,
            parent_cursor,
            labels: String::new(),
            labels_cursor: 0,
            description: String::new(),
            desc_cursor: 0,
            focused_field: CreateField::Title,
            error: None,
            submitting: false,
        }
    }

    pub fn insert_char_at_focused(&mut self, c: char) {
        match self.focused_field {
            CreateField::Title => insert_char(&mut self.title, &mut self.title_cursor, c),
            CreateField::Parent => insert_char(&mut self.parent, &mut self.parent_cursor, c),
            CreateField::Labels => insert_char(&mut self.labels, &mut self.labels_cursor, c),
            CreateField::Description => insert_char(&mut self.description, &mut self.desc_cursor, c),
            CreateField::IssueType | CreateField::Priority => {}
        }
    }

    pub fn delete_char_before_focused(&mut self) {
        match self.focused_field {
            CreateField::Title => delete_char_before(&mut self.title, &mut self.title_cursor),
            CreateField::Parent => delete_char_before(&mut self.parent, &mut self.parent_cursor),
            CreateField::Labels => delete_char_before(&mut self.labels, &mut self.labels_cursor),
            CreateField::Description => delete_char_before(&mut self.description, &mut self.desc_cursor),
            _ => {}
        }
    }

    pub fn move_cursor_left_focused(&mut self) {
        match self.focused_field {
            CreateField::Title => move_cursor_left(&mut self.title_cursor),
            CreateField::Parent => move_cursor_left(&mut self.parent_cursor),
            CreateField::Labels => move_cursor_left(&mut self.labels_cursor),
            CreateField::Description => move_cursor_left(&mut self.desc_cursor),
            _ => {}
        }
    }

    pub fn move_cursor_right_focused(&mut self) {
        match self.focused_field {
            CreateField::Title => move_cursor_right(&self.title, &mut self.title_cursor),
            CreateField::Parent => move_cursor_right(&self.parent, &mut self.parent_cursor),
            CreateField::Labels => move_cursor_right(&self.labels, &mut self.labels_cursor),
            CreateField::Description => move_cursor_right(&self.description, &mut self.desc_cursor),
            _ => {}
        }
    }

    pub fn move_cursor_home_focused(&mut self) {
        match self.focused_field {
            CreateField::Title => self.title_cursor = 0,
            CreateField::Parent => self.parent_cursor = 0,
            CreateField::Labels => self.labels_cursor = 0,
            CreateField::Description => self.desc_cursor = 0,
            _ => {}
        }
    }

    pub fn move_cursor_end_focused(&mut self) {
        match self.focused_field {
            CreateField::Title => self.title_cursor = self.title.chars().count(),
            CreateField::Parent => self.parent_cursor = self.parent.chars().count(),
            CreateField::Labels => self.labels_cursor = self.labels.chars().count(),
            CreateField::Description => self.desc_cursor = self.description.chars().count(),
            _ => {}
        }
    }

    pub fn cycle_type_prev(&mut self) {
        let n = ISSUE_TYPES.len();
        self.issue_type_idx = (self.issue_type_idx + n - 1) % n;
    }

    pub fn cycle_type_next(&mut self) {
        self.issue_type_idx = (self.issue_type_idx + 1) % ISSUE_TYPES.len();
    }

    pub fn cycle_priority_prev(&mut self) {
        let n = PRIORITIES.len();
        self.priority_idx = (self.priority_idx + n - 1) % n;
    }

    pub fn cycle_priority_next(&mut self) {
        self.priority_idx = (self.priority_idx + 1) % PRIORITIES.len();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditField {
    Title,
    IssueType,
    Priority,
    Status,
    Parent,
    Labels,
    Description,
    Assignee,
}

impl EditField {
    pub fn next(&self) -> Self {
        match self {
            Self::Title => Self::IssueType,
            Self::IssueType => Self::Priority,
            Self::Priority => Self::Status,
            Self::Status => Self::Parent,
            Self::Parent => Self::Labels,
            Self::Labels => Self::Description,
            Self::Description => Self::Assignee,
            Self::Assignee => Self::Title,
        }
    }

    pub fn prev(&self) -> Self {
        match self {
            Self::Title => Self::Assignee,
            Self::IssueType => Self::Title,
            Self::Priority => Self::IssueType,
            Self::Status => Self::Priority,
            Self::Parent => Self::Status,
            Self::Labels => Self::Parent,
            Self::Description => Self::Labels,
            Self::Assignee => Self::Description,
        }
    }
}

#[derive(Debug, Clone)]
pub struct EditForm {
    pub task_id: String,
    // Current (editable) values
    pub title: String,
    pub title_cursor: usize,
    pub issue_type_idx: usize,
    pub priority_idx: usize,
    pub status_idx: usize,
    pub parent: String,
    pub parent_cursor: usize,
    pub labels: String,
    pub labels_cursor: usize,
    pub description: String,
    pub desc_cursor: usize,
    pub assignee: String,
    pub assignee_cursor: usize,
    pub focused_field: EditField,
    pub error: Option<String>,
    pub submitting: bool,
    // Original values for diff
    pub orig_title: String,
    pub orig_issue_type_idx: usize,
    pub orig_priority_idx: usize,
    pub orig_status_idx: usize,
    pub orig_parent: String,
    pub orig_labels: String,
    pub orig_description: String,
    pub orig_assignee: String,
}

impl EditForm {
    pub fn insert_char_at_focused(&mut self, c: char) {
        match self.focused_field {
            EditField::Title => insert_char(&mut self.title, &mut self.title_cursor, c),
            EditField::Parent => insert_char(&mut self.parent, &mut self.parent_cursor, c),
            EditField::Labels => insert_char(&mut self.labels, &mut self.labels_cursor, c),
            EditField::Description => insert_char(&mut self.description, &mut self.desc_cursor, c),
            EditField::Assignee => insert_char(&mut self.assignee, &mut self.assignee_cursor, c),
            EditField::IssueType | EditField::Priority | EditField::Status => {}
        }
    }

    pub fn delete_char_before_focused(&mut self) {
        match self.focused_field {
            EditField::Title => delete_char_before(&mut self.title, &mut self.title_cursor),
            EditField::Parent => delete_char_before(&mut self.parent, &mut self.parent_cursor),
            EditField::Labels => delete_char_before(&mut self.labels, &mut self.labels_cursor),
            EditField::Description => delete_char_before(&mut self.description, &mut self.desc_cursor),
            EditField::Assignee => delete_char_before(&mut self.assignee, &mut self.assignee_cursor),
            _ => {}
        }
    }

    pub fn move_cursor_left_focused(&mut self) {
        match self.focused_field {
            EditField::Title => move_cursor_left(&mut self.title_cursor),
            EditField::Parent => move_cursor_left(&mut self.parent_cursor),
            EditField::Labels => move_cursor_left(&mut self.labels_cursor),
            EditField::Description => move_cursor_left(&mut self.desc_cursor),
            EditField::Assignee => move_cursor_left(&mut self.assignee_cursor),
            _ => {}
        }
    }

    pub fn move_cursor_right_focused(&mut self) {
        match self.focused_field {
            EditField::Title => move_cursor_right(&self.title, &mut self.title_cursor),
            EditField::Parent => move_cursor_right(&self.parent, &mut self.parent_cursor),
            EditField::Labels => move_cursor_right(&self.labels, &mut self.labels_cursor),
            EditField::Description => move_cursor_right(&self.description, &mut self.desc_cursor),
            EditField::Assignee => move_cursor_right(&self.assignee, &mut self.assignee_cursor),
            _ => {}
        }
    }

    pub fn move_cursor_home_focused(&mut self) {
        match self.focused_field {
            EditField::Title => self.title_cursor = 0,
            EditField::Parent => self.parent_cursor = 0,
            EditField::Labels => self.labels_cursor = 0,
            EditField::Description => self.desc_cursor = 0,
            EditField::Assignee => self.assignee_cursor = 0,
            _ => {}
        }
    }

    pub fn move_cursor_end_focused(&mut self) {
        match self.focused_field {
            EditField::Title => self.title_cursor = self.title.chars().count(),
            EditField::Parent => self.parent_cursor = self.parent.chars().count(),
            EditField::Labels => self.labels_cursor = self.labels.chars().count(),
            EditField::Description => self.desc_cursor = self.description.chars().count(),
            EditField::Assignee => self.assignee_cursor = self.assignee.chars().count(),
            _ => {}
        }
    }

    pub fn cycle_type_prev(&mut self) {
        let n = ISSUE_TYPES.len();
        self.issue_type_idx = (self.issue_type_idx + n - 1) % n;
    }

    pub fn cycle_type_next(&mut self) {
        self.issue_type_idx = (self.issue_type_idx + 1) % ISSUE_TYPES.len();
    }

    pub fn cycle_priority_prev(&mut self) {
        let n = PRIORITIES.len();
        self.priority_idx = (self.priority_idx + n - 1) % n;
    }

    pub fn cycle_priority_next(&mut self) {
        self.priority_idx = (self.priority_idx + 1) % PRIORITIES.len();
    }

    pub fn cycle_status_prev(&mut self) {
        let n = STATUS_VALUES.len();
        self.status_idx = (self.status_idx + n - 1) % n;
    }

    pub fn cycle_status_next(&mut self) {
        self.status_idx = (self.status_idx + 1) % STATUS_VALUES.len();
    }
}

fn insert_char(s: &mut String, cursor: &mut usize, c: char) {
    let byte_pos = s.char_indices().nth(*cursor).map(|(i, _)| i).unwrap_or(s.len());
    s.insert(byte_pos, c);
    *cursor += 1;
}

fn delete_char_before(s: &mut String, cursor: &mut usize) {
    if *cursor > 0 {
        let char_idx = *cursor - 1;
        if let Some((byte_pos, c)) = s.char_indices().nth(char_idx) {
            s.drain(byte_pos..byte_pos + c.len_utf8());
            *cursor -= 1;
        }
    }
}

fn move_cursor_left(cursor: &mut usize) {
    if *cursor > 0 {
        *cursor -= 1;
    }
}

fn move_cursor_right(s: &str, cursor: &mut usize) {
    if *cursor < s.chars().count() {
        *cursor += 1;
    }
}

// ── Timeline helper ───────────────────────────────────────────────────────────

/// Build a unified, chronologically sorted timeline from history diffs and comments.
fn build_timeline(history: Vec<HistoryEntry>, comments: Vec<Comment>) -> Vec<TimelineEntry> {
    let mut entries: Vec<TimelineEntry> = Vec::new();

    // bd history returns newest-first; reverse to oldest-first for diffing
    let mut history = history;
    history.reverse();

    for (i, h) in history.iter().enumerate() {
        let ts = h.commit_date.clone();
        let actor = Some(h.committer.clone());

        if i == 0 {
            entries.push(TimelineEntry {
                timestamp: ts,
                entry_type: "created".to_string(),
                actor,
                summary: "Task created".to_string(),
                detail: None,
                body: None,
            });
        } else {
            let prev = &history[i - 1].issue;
            let curr = &h.issue;

            if prev.status != curr.status {
                if let Some(ref new_s) = curr.status {
                    entries.push(TimelineEntry {
                        timestamp: ts.clone(),
                        entry_type: "status_changed".to_string(),
                        actor: actor.clone(),
                        summary: format!("Status → {}", new_s),
                        detail: prev.status.clone().map(|s| format!("was: {}", s)),
                        body: None,
                    });
                }
            }

            if prev.priority != curr.priority {
                if let Some(new_p) = curr.priority {
                    entries.push(TimelineEntry {
                        timestamp: ts.clone(),
                        entry_type: "priority_changed".to_string(),
                        actor: actor.clone(),
                        summary: format!("Priority → P{}", new_p),
                        detail: prev.priority.map(|p| format!("was: P{}", p)),
                        body: None,
                    });
                }
            }

            if prev.owner != curr.owner {
                entries.push(TimelineEntry {
                    timestamp: ts.clone(),
                    entry_type: "owner_changed".to_string(),
                    actor: actor.clone(),
                    summary: format!(
                        "Owner → {}",
                        curr.owner.as_deref().unwrap_or("unassigned")
                    ),
                    detail: prev.owner.clone().map(|o| format!("was: {}", o)),
                    body: None,
                });
            }

            if prev.notes != curr.notes && curr.notes.is_some() {
                entries.push(TimelineEntry {
                    timestamp: ts.clone(),
                    entry_type: "notes_updated".to_string(),
                    actor: actor.clone(),
                    summary: "Notes updated".to_string(),
                    detail: None,
                    body: None,
                });
            }

            if prev.closed_at.is_none() && curr.closed_at.is_some() {
                entries.push(TimelineEntry {
                    timestamp: ts.clone(),
                    entry_type: "closed".to_string(),
                    actor: actor.clone(),
                    summary: "Task closed".to_string(),
                    detail: None,
                    body: None,
                });
            }
        }
    }

    for comment in comments {
        entries.push(TimelineEntry {
            timestamp: comment.created_at.clone().unwrap_or_default(),
            entry_type: "comment".to_string(),
            actor: comment.author.clone(),
            summary: "Comment".to_string(),
            detail: None,
            body: Some(comment.body.clone()),
        });
    }

    entries.sort_by(|a, b| a.timestamp.cmp(&b.timestamp));
    entries
}

// ── Events & Actions ──────────────────────────────────────────────────────────

#[allow(dead_code)]
pub enum AppEvent {
    FilterLoaded(ViewFilter, Vec<Task>),
    DetailLoaded(Box<TaskDetail>),
    CommentsLoaded(String, Vec<Comment>),
    CommentAdded(String),
    CommentFailed(String),
    TimelineLoaded(String, Vec<TimelineEntry>),
    Error(String),
    TaskCreated(String),
    CreateFailed(String),
    TaskUpdated(String),    // task id
    UpdateFailed(String),   // error message
    ActionCompleted(String, bool), // (message, is_success)
    UserLoaded(String),
    AllLabelsLoaded(Vec<String>),
    LabelAdded(String),    // task_id
    LabelRemoved(String),  // task_id
    LabelFailed(String),
    // bdview-1yh: lifecycle action results
    TaskClaimed(String),
    ClaimFailed(String),
    TaskClosed(Vec<String>),
    CloseFailed(String),
    TaskReopened,
    ReopenFailed(String),
    // bdview-cb9: presets
    PresetsLoaded(Vec<FilterPreset>),
    // ramiel-7ml: critical path engine
    ImpactDataLoaded(HashMap<String, f64>, HashSet<String>),
    // ramiel-pjd.2: stale issue detection
    StaleDataLoaded(Vec<StaleTask>, Vec<TriageSuggestion>),
    // ramiel-kph: velocity analytics
    VelocityLoaded(Box<VelocityData>, VelocityMetrics, Vec<EpicStatus>),
}

#[derive(Debug, Clone)]
pub enum PendingAction {
    Claim(String),                   // task_id
    Close(String),                   // task_id
    CloseWithReason(String, String), // (task_id, reason_input)
    Reopen(String),                  // task_id
}

// ── Tree item ─────────────────────────────────────────────────────────────────

/// A single visible row in the tree list.
#[derive(Debug, Clone)]
pub struct TreeItem {
    pub task_idx: usize,     // index into current_tasks()
    pub depth: usize,
    pub has_children: bool,
    pub is_expanded: bool,
}

// ── App state ─────────────────────────────────────────────────────────────────

pub struct App {
    // Per-filter caches — loaded once at startup, only replaced on 'r'
    pub raw_cache: [Option<Vec<Task>>; FILTER_COUNT],
    pub visible_cache: Vec<Task>,
    pub loads_done: usize,

    pub detail: Option<Box<TaskDetail>>,
    pub detail_cache: HashMap<String, Box<TaskDetail>>,
    pub selected_idx: usize,
    pub detail_scroll: u16,

    // UI mode
    pub focus: Focus,
    pub view_mode: ViewMode,
    pub filter: ViewFilter,
    pub search: String,
    pub search_mode: bool,

    // Filter/sort state
    pub sort_field: SortField,
    pub sort_ascending: bool,
    pub priority_filter: Option<PriorityFilter>,
    pub type_filter: Option<String>,
    pub my_tasks: bool,
    pub overdue_only: bool,
    pub current_user: Option<String>,

    // Label management state
    pub all_labels: Vec<String>,
    pub label_filter: Vec<String>,
    pub label_input: Option<LabelInput>,

    // App mode (browsing vs creating vs editing)
    pub mode: AppMode,
    pub create_form: Option<CreateForm>,
    pub edit_form: Option<EditForm>,
    pub status_message: Option<String>,

    // Tree expansion state
    pub expanded: HashSet<String>,

    // Comments state
    pub comments_cache: HashMap<String, Vec<Comment>>,
    pub adding_comment: bool,
    pub comment_input: String,
    pub comment_error: Option<String>,
    pub message: Option<String>,

    // Timeline state
    pub timeline_cache: HashMap<String, Vec<TimelineEntry>>,

    // Async state
    pub loading: bool,
    pub error: Option<String>,

    // Lifecycle action state
    pub pending_action: Option<PendingAction>,
    pub action_message: Option<(String, bool, Instant)>, // (msg, is_success, when)
    pub action_message_ticks: u8,

    // Filter presets (bdview-cb9)
    pub presets: Vec<FilterPreset>,
    pub active_preset: Option<String>,
    pub preset_input: Option<PresetInput>,
    pub show_preset_picker: bool,
    pub preset_picker_idx: usize,

    // Critical path engine data
    pub impact_scores: HashMap<String, f64>,
    pub critical_path_set: HashSet<String>,

    // Stale issue data (ramiel-pjd.2)
    pub stale_tasks: HashMap<String, StaleTask>,
    pub triage_suggestions: HashMap<String, TriageSuggestion>,
    pub show_triage_nudge: bool,

    // Velocity analytics (ramiel-kph)
    pub velocity_data: Option<Box<VelocityData>>,
    pub velocity_metrics: Option<VelocityMetrics>,
    pub velocity_epics: Vec<EpicStatus>,
    pub velocity_loading: bool,

    // Channels
    pub tx: mpsc::Sender<AppEvent>,
    pub rx: mpsc::Receiver<AppEvent>,
}

impl App {
    pub fn new(tx: mpsc::Sender<AppEvent>, rx: mpsc::Receiver<AppEvent>) -> Self {
        Self {
            raw_cache: Default::default(),
            visible_cache: Vec::new(),
            loads_done: 0,
            detail: None,
            detail_cache: HashMap::new(),
            selected_idx: 0,
            detail_scroll: 0,
            focus: Focus::List,
            view_mode: ViewMode::Detail,
            filter: ViewFilter::Ready,
            search: String::new(),
            search_mode: false,
            sort_field: SortField::Priority,
            sort_ascending: true,
            priority_filter: None,
            type_filter: None,
            my_tasks: false,
            overdue_only: false,
            current_user: None,
            all_labels: Vec::new(),
            label_filter: Vec::new(),
            label_input: None,
            mode: AppMode::Browsing,
            create_form: None,
            edit_form: None,
            status_message: None,
            expanded: HashSet::new(),
            comments_cache: HashMap::new(),
            adding_comment: false,
            comment_input: String::new(),
            comment_error: None,
            message: None,
            timeline_cache: HashMap::new(),
            loading: true,
            error: None,
            pending_action: None,
            action_message: None,
            action_message_ticks: 0,
            presets: Vec::new(),
            active_preset: None,
            preset_input: None,
            show_preset_picker: false,
            preset_picker_idx: 0,
            impact_scores: HashMap::new(),
            critical_path_set: HashSet::new(),
            stale_tasks: HashMap::new(),
            triage_suggestions: HashMap::new(),
            show_triage_nudge: false,
            velocity_data: None,
            velocity_metrics: None,
            velocity_epics: Vec::new(),
            velocity_loading: false,
            tx,
            rx,
        }
    }

    /// Tasks for the current filter after all filters/sort applied.
    pub fn current_tasks(&self) -> &[Task] {
        &self.visible_cache
    }

    /// Total unfiltered count for current filter (for header display).
    pub fn raw_task_count(&self) -> usize {
        self.raw_cache[self.filter.index()]
            .as_deref()
            .unwrap_or(&[])
            .len()
    }

    /// Recompute visible_cache from raw_cache applying all active filters and sort.
    pub fn recompute_visible(&mut self) {
        let raw: Vec<Task> = self.raw_cache[self.filter.index()]
            .as_deref()
            .unwrap_or(&[])
            .to_vec();

        let today = Utc::now().date_naive();
        let priority_filter = self.priority_filter;
        let type_filter = self.type_filter.clone();
        let my_tasks = self.my_tasks;
        let overdue_only = self.overdue_only;
        let current_user = self.current_user.clone();
        let label_filter = self.label_filter.clone();
        let sort_field = self.sort_field;
        let sort_ascending = self.sort_ascending;

        let mut visible: Vec<Task> = raw.into_iter().filter(|t| {
            if let Some(pf) = priority_filter {
                if !pf.matches(t.priority) {
                    return false;
                }
            }
            if let Some(ref tf) = type_filter {
                if t.issue_type.as_deref() != Some(tf.as_str()) {
                    return false;
                }
            }
            if my_tasks {
                let matches = current_user.as_deref()
                    .map_or(false, |u| t.owner.as_deref() == Some(u));
                if !matches {
                    return false;
                }
            }
            if overdue_only {
                match t.due.as_deref()
                    .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
                {
                    Some(due_date) => {
                        if due_date >= today {
                            return false;
                        }
                    }
                    None => return false,
                }
            }
            if !label_filter.is_empty() {
                let task_labels = t.labels.as_deref().unwrap_or(&[]);
                if !label_filter.iter().all(|lf| task_labels.contains(lf)) {
                    return false;
                }
            }
            true
        }).collect();

        let impact_scores = &self.impact_scores;
        visible.sort_by(|a, b| {
            let ord = match sort_field {
                SortField::Priority => {
                    let pa = a.priority.unwrap_or(999);
                    let pb = b.priority.unwrap_or(999);
                    pa.cmp(&pb)
                }
                SortField::Impact => {
                    let sa = impact_scores.get(&a.id).copied().unwrap_or(0.0);
                    let sb = impact_scores.get(&b.id).copied().unwrap_or(0.0);
                    sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal)
                }
                SortField::Created => a.created_at.as_deref().unwrap_or("")
                    .cmp(b.created_at.as_deref().unwrap_or("")),
                SortField::Updated => a.updated_at.as_deref().unwrap_or("")
                    .cmp(b.updated_at.as_deref().unwrap_or("")),
                SortField::Title => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
                SortField::Id => a.id.cmp(&b.id),
            };
            if sort_ascending { ord } else { ord.reverse() }
        });

        self.visible_cache = visible;
        self.selected_idx = 0;
        self.detail = None;
        self.detail_scroll = 0;
    }

    /// Build the visible tree items for the task list, respecting search and expand state.
    pub fn tree_items(&self) -> Vec<TreeItem> {
        let tasks = self.current_tasks();
        let search_lower = self.search.to_lowercase();

        // While searching: flat results, no tree structure
        if !search_lower.is_empty() {
            return tasks
                .iter()
                .enumerate()
                .filter(|(_, t)| {
                    t.id.to_lowercase().contains(&search_lower)
                        || t.title.to_lowercase().contains(&search_lower)
                })
                .map(|(i, _)| TreeItem {
                    task_idx: i,
                    depth: 0,
                    has_children: false,
                    is_expanded: false,
                })
                .collect();
        }

        // Build parent → children map (by index)
        let id_to_idx: HashMap<&str, usize> = tasks
            .iter()
            .enumerate()
            .map(|(i, t)| (t.id.as_str(), i))
            .collect();

        let mut children_of: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut roots: Vec<usize> = Vec::new();

        for (i, task) in tasks.iter().enumerate() {
            match task.parent.as_deref().and_then(|p| id_to_idx.get(p)) {
                Some(&parent_idx) => {
                    children_of.entry(parent_idx).or_default().push(i);
                }
                None => roots.push(i),
            }
        }

        // Iterative DFS — stack stores (task_idx, depth)
        let mut result: Vec<TreeItem> = Vec::new();
        let mut stack: Vec<(usize, usize)> =
            roots.into_iter().rev().map(|i| (i, 0)).collect();

        while let Some((idx, depth)) = stack.pop() {
            let task = &tasks[idx];
            let children = children_of.get(&idx);
            let has_children = children.map_or(false, |c| !c.is_empty());
            let is_expanded = has_children && self.expanded.contains(&task.id);

            result.push(TreeItem {
                task_idx: idx,
                depth,
                has_children,
                is_expanded,
            });

            if is_expanded {
                if let Some(ch) = children {
                    for &child_idx in ch.iter().rev() {
                        stack.push((child_idx, depth + 1));
                    }
                }
            }
        }

        result
    }

    pub fn selected_task(&self) -> Option<&Task> {
        let items = self.tree_items();
        items
            .get(self.selected_idx)
            .map(|item| &self.current_tasks()[item.task_idx])
    }

    /// Set of task IDs that appear in the Blocked filter cache.
    pub fn blocked_ids(&self) -> HashSet<String> {
        self.raw_cache[ViewFilter::Blocked.index()]
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .map(|t| t.id.clone())
            .collect()
    }

    /// Display status for a task — cross-references blocked cache so
    /// blocked tasks show correctly in every filter view.
    pub fn display_status<'a>(&self, task: &'a Task) -> &'a str {
        if task.status == "open" && self.blocked_ids().contains(&task.id) {
            "blocked"
        } else {
            &task.status
        }
    }

    /// Get the impact score for a task (0.0 if not computed yet).
    pub fn impact_score(&self, task_id: &str) -> f64 {
        self.impact_scores.get(task_id).copied().unwrap_or(0.0)
    }

    /// Check if a task is on the critical path.
    pub fn is_on_critical_path(&self, task_id: &str) -> bool {
        self.critical_path_set.contains(task_id)
    }

    pub fn move_down(&mut self) {
        let count = self.tree_items().len();
        if count == 0 {
            return;
        }
        if self.selected_idx + 1 < count {
            self.selected_idx += 1;
            self.detail = None;
            self.detail_scroll = 0;
            self.update_triage_nudge();
        }
    }

    pub fn move_up(&mut self) {
        if self.selected_idx > 0 {
            self.selected_idx -= 1;
            self.detail = None;
            self.detail_scroll = 0;
            self.update_triage_nudge();
        }
    }

    pub fn jump_top(&mut self) {
        if self.selected_idx != 0 {
            self.selected_idx = 0;
            self.detail = None;
            self.detail_scroll = 0;
            self.update_triage_nudge();
        }
    }

    pub fn jump_bottom(&mut self) {
        let count = self.tree_items().len();
        if count > 0 {
            let last = count - 1;
            if self.selected_idx != last {
                self.selected_idx = last;
                self.detail = None;
                self.detail_scroll = 0;
                self.update_triage_nudge();
            }
        }
    }

    /// Toggle expand/collapse on the selected tree node.
    pub fn toggle_expand(&mut self) {
        let items = self.tree_items();
        if let Some(item) = items.get(self.selected_idx) {
            if item.has_children {
                let id = self.current_tasks()[item.task_idx].id.clone();
                if self.expanded.contains(&id) {
                    self.expanded.remove(&id);
                } else {
                    self.expanded.insert(id);
                }
            }
        }
    }

    /// Switch filter instantly — no fetch, uses cached data.
    pub fn cycle_filter(&mut self) {
        self.filter = self.filter.next();
        self.recompute_visible();
        self.active_preset = None;
        if let Some(task) = self.selected_task() {
            let id = task.id.clone();
            self.fetch_detail(id);
        }
        self.update_triage_nudge();
    }

    pub fn cycle_sort(&mut self) {
        self.sort_field = self.sort_field.next();
        self.recompute_visible();
    }

    pub fn reverse_sort(&mut self) {
        self.sort_ascending = !self.sort_ascending;
        self.recompute_visible();
    }

    pub fn cycle_priority_filter(&mut self) {
        self.priority_filter = match self.priority_filter {
            None => Some(PriorityFilter::Exact(0)),
            Some(pf) => pf.next(),
        };
        self.active_preset = None;
        self.recompute_visible();
    }

    pub fn cycle_type_filter(&mut self) {
        let current = self.type_filter.as_deref();
        let idx = TYPE_CYCLE.iter().position(|&x| x == current).unwrap_or(0);
        let next_idx = (idx + 1) % TYPE_CYCLE.len();
        self.type_filter = TYPE_CYCLE[next_idx].map(|s| s.to_string());
        self.recompute_visible();
    }

    pub fn toggle_my_tasks(&mut self) {
        self.my_tasks = !self.my_tasks;
        self.recompute_visible();
    }

    pub fn toggle_overdue(&mut self) {
        self.overdue_only = !self.overdue_only;
        self.recompute_visible();
    }

    pub fn reset_filters(&mut self) {
        self.priority_filter = None;
        self.type_filter = None;
        self.my_tasks = false;
        self.overdue_only = false;
        self.label_filter.clear();
        self.sort_field = SortField::Priority;
        self.sort_ascending = true;
        self.active_preset = None;
        self.recompute_visible();
    }

    /// Get stale info for a task, if any.
    pub fn stale_info(&self, task_id: &str) -> Option<&StaleTask> {
        self.stale_tasks.get(task_id)
    }

    /// Get triage suggestion for a task, if any.
    #[allow(dead_code)]
    pub fn triage_suggestion(&self, task_id: &str) -> Option<&TriageSuggestion> {
        self.triage_suggestions.get(task_id)
    }

    /// Number of stale tasks.
    pub fn stale_count(&self) -> usize {
        self.stale_tasks.len()
    }

    /// Dismiss the triage nudge overlay for the current task.
    pub fn dismiss_triage_nudge(&mut self) {
        self.show_triage_nudge = false;
    }

    /// Auto-show triage nudge if the currently selected task is stale.
    pub fn update_triage_nudge(&mut self) {
        self.show_triage_nudge = self.selected_task()
            .map_or(false, |t| self.stale_tasks.contains_key(&t.id));
    }

    pub fn has_active_filters(&self) -> bool {
        self.priority_filter.is_some()
            || self.type_filter.is_some()
            || self.my_tasks
            || self.overdue_only
            || !self.label_filter.is_empty()
            || self.sort_field != SortField::Priority
            || !self.sort_ascending
    }

    pub fn scroll_detail_down(&mut self) {
        self.detail_scroll = self.detail_scroll.saturating_add(1);
    }

    pub fn scroll_detail_up(&mut self) {
        self.detail_scroll = self.detail_scroll.saturating_sub(1);
    }

    pub fn toggle_view(&mut self) {
        self.view_mode = match self.view_mode {
            ViewMode::Detail => ViewMode::Graph,
            ViewMode::Graph => ViewMode::Detail,
            ViewMode::Comments | ViewMode::Timeline | ViewMode::Velocity => ViewMode::Detail,
        };
        self.detail_scroll = 0;
    }

    /// Cycle: Detail/Graph → Comments → Timeline → Detail
    pub fn toggle_comments(&mut self) {
        self.view_mode = match self.view_mode {
            ViewMode::Comments => ViewMode::Timeline,
            ViewMode::Timeline => ViewMode::Detail,
            _ => ViewMode::Comments,
        };
        self.detail_scroll = 0;
        let id = self.selected_task().map(|t| t.id.clone());
        if let Some(id) = id {
            match self.view_mode {
                ViewMode::Comments => self.fetch_comments(id),
                ViewMode::Timeline => self.fetch_timeline(id),
                _ => {}
            }
        }
    }

    // --- Velocity analytics (ramiel-kph) ---

    /// Toggle into/out of velocity view.
    pub fn toggle_velocity(&mut self) {
        if self.view_mode == ViewMode::Velocity {
            self.view_mode = ViewMode::Detail;
        } else {
            self.view_mode = ViewMode::Velocity;
            self.fetch_velocity();
        }
        self.detail_scroll = 0;
    }

    /// Fetch velocity data asynchronously.
    pub fn fetch_velocity(&mut self) {
        if self.velocity_data.is_some() && !self.velocity_loading {
            return; // already cached
        }
        self.velocity_loading = true;
        let tx = self.tx.clone();
        tokio::spawn(async move {
            match crate::beads::harvest_velocity_data().await {
                Ok(data) => {
                    let metrics = crate::beads::compute_velocity_metrics(&data);
                    let epics = data.epic_progress.clone();
                    let _ = tx
                        .send(AppEvent::VelocityLoaded(Box::new(data), metrics, epics))
                        .await;
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::Error(e.to_string())).await;
                }
            }
        });
    }

    // --- Filter presets (bdview-cb9) ---

    /// Start the "save preset" name-input flow.
    pub fn start_preset_input(&mut self) {
        self.preset_input = Some(PresetInput {
            name: String::new(),
            overwrite_confirm: false,
        });
    }

    /// Called when user presses Enter in preset name input.
    pub fn try_save_preset_input(&mut self) {
        let name = match &self.preset_input {
            Some(pi) if !pi.overwrite_confirm => pi.name.trim().to_string(),
            _ => return,
        };
        if name.is_empty() {
            return;
        }
        let exists = self.presets.iter().any(|p| p.name == name);
        if exists {
            if let Some(ref mut pi) = self.preset_input {
                pi.overwrite_confirm = true;
            }
        } else {
            self.save_preset(name);
            self.preset_input = None;
        }
    }

    /// Called when user confirms overwrite with 'y'.
    pub fn confirm_preset_overwrite(&mut self) {
        let name = match &self.preset_input {
            Some(pi) if pi.overwrite_confirm => pi.name.trim().to_string(),
            _ => return,
        };
        self.save_preset(name);
        self.preset_input = None;
    }

    /// Capture the current filter state into a named preset and persist it.
    pub fn save_preset(&mut self, name: String) {
        let preset = self.current_filter_state_as_preset(name.clone());
        if let Some(idx) = self.presets.iter().position(|p| p.name == name) {
            self.presets[idx] = preset;
        } else {
            self.presets.push(preset);
        }
        self.active_preset = Some(name);
        self.status_message = Some(format!("Preset saved: {}", self.active_preset.as_deref().unwrap_or("")));
        self.action_message_ticks = 20;
        let presets = self.presets.clone();
        tokio::spawn(async move {
            let _ = crate::config::save_presets(&presets).await;
        });
    }

    fn current_filter_state_as_preset(&self, name: String) -> FilterPreset {
        FilterPreset {
            name,
            status_filter: match self.filter {
                ViewFilter::Ready => "ready".to_string(),
                ViewFilter::InProgress => "in_progress".to_string(),
                ViewFilter::Blocked => "blocked".to_string(),
                ViewFilter::All => "all".to_string(),
                ViewFilter::Stale => "stale".to_string(),
            },
            priority_filter: self.priority_filter.map(|pf| match pf {
                PriorityFilter::Exact(p) => p.to_string(),
                PriorityFilter::Range(lo, hi) => format!("{}-{}", lo, hi),
            }),
            type_filter: self.type_filter.clone(),
            my_tasks: self.my_tasks,
            overdue_only: self.overdue_only,
            sort_field: match self.sort_field {
                SortField::Priority => "priority".to_string(),
                SortField::Impact => "impact".to_string(),
                SortField::Created => "created".to_string(),
                SortField::Updated => "updated".to_string(),
                SortField::Title => "title".to_string(),
                SortField::Id => "id".to_string(),
            },
            sort_ascending: self.sort_ascending,
            search: if self.search.is_empty() {
                None
            } else {
                Some(self.search.clone())
            },
        }
    }

    /// Apply a preset by index, updating all filter state.
    pub fn apply_preset(&mut self, index: usize) {
        let preset = match self.presets.get(index) {
            Some(p) => p.clone(),
            None => return,
        };
        self.filter = match preset.status_filter.as_str() {
            "ready" => ViewFilter::Ready,
            "in_progress" => ViewFilter::InProgress,
            "blocked" => ViewFilter::Blocked,
            _ => ViewFilter::All,
        };
        self.priority_filter = preset.priority_filter.as_deref().and_then(parse_priority_filter);
        self.type_filter = preset.type_filter.clone();
        self.my_tasks = preset.my_tasks;
        self.overdue_only = preset.overdue_only;
        self.sort_field = match preset.sort_field.as_str() {
            "impact" => SortField::Impact,
            "created" => SortField::Created,
            "updated" => SortField::Updated,
            "title" => SortField::Title,
            "id" => SortField::Id,
            _ => SortField::Priority,
        };
        self.sort_ascending = preset.sort_ascending;
        if let Some(ref s) = preset.search {
            self.search = s.clone();
        } else {
            self.search.clear();
        }
        self.active_preset = Some(preset.name.clone());
        self.recompute_visible();
        self.selected_idx = 0;
        self.detail = None;
        self.detail_scroll = 0;
        self.status_message = Some(format!("Loaded preset: {}", preset.name));
        self.action_message_ticks = 20;
    }

    /// Delete a preset by index.
    pub fn delete_preset(&mut self, index: usize) {
        if index >= self.presets.len() {
            return;
        }
        let name = self.presets[index].name.clone();
        self.presets.remove(index);
        if self.active_preset.as_deref() == Some(&name) {
            self.active_preset = None;
        }
        if self.preset_picker_idx >= self.presets.len() && !self.presets.is_empty() {
            self.preset_picker_idx = self.presets.len() - 1;
        }
        let presets = self.presets.clone();
        tokio::spawn(async move {
            let _ = crate::config::save_presets(&presets).await;
        });
    }

    /// Compact summary of a preset's filters for display in the picker.
    pub fn preset_summary(&self, preset: &FilterPreset) -> String {
        let mut parts = Vec::new();
        if preset.status_filter != "all" {
            parts.push(preset.status_filter.to_uppercase());
        }
        if let Some(ref pf) = preset.priority_filter {
            parts.push(format!("PRI:{}", pf));
        }
        if let Some(ref tf) = preset.type_filter {
            parts.push(tf.to_uppercase());
        }
        if preset.my_tasks {
            parts.push("@ME".to_string());
        }
        if preset.overdue_only {
            parts.push("!DUE".to_string());
        }
        if preset.sort_field != "priority" || !preset.sort_ascending {
            let dir = if preset.sort_ascending { "▲" } else { "▼" };
            parts.push(format!("SORT:{}{}", preset.sort_field.to_uppercase(), dir));
        }
        if parts.is_empty() {
            "ALL".to_string()
        } else {
            parts.join(" ")
        }
    }

    pub fn open_preset_picker(&mut self) {
        self.show_preset_picker = true;
        self.preset_picker_idx = 0;
    }

    pub fn close_preset_picker(&mut self) {
        self.show_preset_picker = false;
    }

    pub fn fetch_comments(&mut self, id: String) {
        if self.comments_cache.contains_key(&id) {
            return;
        }
        let tx = self.tx.clone();
        tokio::spawn(async move {
            match crate::beads::get_comments(&id).await {
                Ok(comments) => {
                    let _ = tx.send(AppEvent::CommentsLoaded(id, comments)).await;
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::Error(e.to_string())).await;
                }
            }
        });
    }

    pub fn fetch_timeline(&mut self, id: String) {
        if self.timeline_cache.contains_key(&id) {
            return;
        }
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let history = crate::beads::get_history(&id).await;
            let comments = crate::beads::get_comments(&id).await;
            match (history, comments) {
                (Ok(history), Ok(comments)) => {
                    let entries = build_timeline(history, comments);
                    let _ = tx.send(AppEvent::TimelineLoaded(id, entries)).await;
                }
                (Err(e), _) | (_, Err(e)) => {
                    let _ = tx.send(AppEvent::Error(e.to_string())).await;
                }
            }
        });
    }

    // ── Label management ──────────────────────────────────────────────────────

    /// Open the Add Label input for the currently selected task.
    pub fn open_label_add(&mut self) {
        if self.selected_task().is_none() {
            return;
        }
        let suggestions = self.all_labels.clone();
        self.label_input = Some(LabelInput {
            mode: LabelInputMode::Add,
            text: String::new(),
            suggestions,
            suggestion_idx: 0,
        });
    }

    /// Open the Remove Label selector for the currently selected task.
    pub fn open_label_remove(&mut self) {
        let labels = self.selected_task()
            .and_then(|t| t.labels.clone())
            .unwrap_or_default();

        if labels.is_empty() {
            self.message = Some("No labels to remove".to_string());
            return;
        }

        self.label_input = Some(LabelInput {
            mode: LabelInputMode::RemoveSelect,
            text: String::new(),
            suggestions: labels,
            suggestion_idx: 0,
        });
    }

    /// Open the label filter input (# key).
    pub fn open_label_filter(&mut self) {
        let suggestions = self.all_labels.clone();
        self.label_input = Some(LabelInput {
            mode: LabelInputMode::Filter,
            text: String::new(),
            suggestions,
            suggestion_idx: 0,
        });
    }

    /// Update suggestion list when the user types in Add or Filter mode.
    pub fn update_label_suggestions(&mut self) {
        if let Some(ref mut input) = self.label_input {
            if input.mode == LabelInputMode::RemoveSelect {
                return; // suggestions are the task's labels, already set
            }
            let text = input.text.to_lowercase();
            if text.is_empty() {
                input.suggestions = self.all_labels.clone();
            } else {
                input.suggestions = self.all_labels.iter()
                    .filter(|l| l.to_lowercase().contains(&text))
                    .cloned()
                    .collect();
            }
            if input.suggestion_idx >= input.suggestions.len() {
                input.suggestion_idx = 0;
            }
        }
    }

    pub fn label_input_move_up(&mut self) {
        if let Some(ref mut input) = self.label_input {
            if !input.suggestions.is_empty() {
                let n = input.suggestions.len();
                input.suggestion_idx = (input.suggestion_idx + n - 1) % n;
            }
        }
    }

    pub fn label_input_move_down(&mut self) {
        if let Some(ref mut input) = self.label_input {
            if !input.suggestions.is_empty() {
                input.suggestion_idx = (input.suggestion_idx + 1) % input.suggestions.len();
            }
        }
    }

    pub fn label_input_tab_complete(&mut self) {
        if let Some(ref mut input) = self.label_input {
            if input.mode != LabelInputMode::RemoveSelect {
                if let Some(suggestion) = input.suggestions.get(input.suggestion_idx) {
                    input.text = suggestion.clone();
                    input.suggestion_idx = 0;
                    // re-filter suggestions
                    let text = input.text.to_lowercase();
                    input.suggestions = self.all_labels.iter()
                        .filter(|l| l.to_lowercase().contains(&text))
                        .cloned()
                        .collect();
                }
            }
        }
    }

    pub fn label_input_type(&mut self, c: char) {
        if let Some(ref mut input) = self.label_input {
            if input.mode != LabelInputMode::RemoveSelect {
                input.text.push(c);
            }
        }
        self.update_label_suggestions();
    }

    pub fn label_input_backspace(&mut self) {
        if let Some(ref mut input) = self.label_input {
            if input.mode != LabelInputMode::RemoveSelect {
                input.text.pop();
            }
        }
        self.update_label_suggestions();
    }

    pub fn label_input_cancel(&mut self) {
        self.label_input = None;
    }

    /// Submit the current label input action.
    pub fn label_input_submit(&mut self) {
        let input = match self.label_input.take() {
            Some(i) => i,
            None => return,
        };

        match input.mode {
            LabelInputMode::Add => {
                // Use selected suggestion text if idx is valid, else typed text
                let label = if !input.suggestions.is_empty() && !input.text.is_empty() {
                    input.suggestions.get(input.suggestion_idx)
                        .cloned()
                        .unwrap_or(input.text.clone())
                } else {
                    input.text.clone()
                };
                let label = label.trim().to_string();
                if label.is_empty() {
                    return;
                }
                if let Some(task) = self.selected_task() {
                    let id = task.id.clone();
                    let tx = self.tx.clone();
                    tokio::spawn(async move {
                        match crate::beads::add_label(&id, &label).await {
                            Ok(()) => {
                                let _ = tx.send(AppEvent::LabelAdded(id)).await;
                            }
                            Err(e) => {
                                let _ = tx.send(AppEvent::LabelFailed(e.to_string())).await;
                            }
                        }
                    });
                }
            }
            LabelInputMode::RemoveSelect => {
                if let Some(label) = input.suggestions.get(input.suggestion_idx).cloned() {
                    if let Some(task) = self.selected_task() {
                        let id = task.id.clone();
                        let tx = self.tx.clone();
                        tokio::spawn(async move {
                            match crate::beads::remove_label(&id, &label).await {
                                Ok(()) => {
                                    let _ = tx.send(AppEvent::LabelRemoved(id)).await;
                                }
                                Err(e) => {
                                    let _ = tx.send(AppEvent::LabelFailed(e.to_string())).await;
                                }
                            }
                        });
                    }
                }
            }
            LabelInputMode::Filter => {
                let label = if !input.suggestions.is_empty() && !input.text.is_empty() {
                    input.suggestions.get(input.suggestion_idx)
                        .cloned()
                        .unwrap_or(input.text.clone())
                } else {
                    input.text.clone()
                };
                let label = label.trim().to_string();
                if !label.is_empty() && !self.label_filter.contains(&label) {
                    self.label_filter.push(label);
                    self.recompute_visible();
                }
            }
        }
    }

    pub fn fetch_all_labels(&mut self) {
        let tx = self.tx.clone();
        tokio::spawn(async move {
            match crate::beads::list_all_labels().await {
                Ok(labels) => {
                    let _ = tx.send(AppEvent::AllLabelsLoaded(labels)).await;
                }
                Err(_) => {} // silently ignore — labels are best-effort
            }
        });
    }

    // ── Lifecycle action helpers ──────────────────────────────────────────────

    /// Initiate a claim, close, or reopen confirmation for the selected task.
    pub fn initiate_action(&mut self, make: fn(String) -> PendingAction) {
        if let Some(task) = self.selected_task() {
            self.pending_action = Some(make(task.id.clone()));
            self.action_message = None;
        }
    }

    /// Switch Close → CloseWithReason to start reason text entry.
    pub fn start_reason_input(&mut self) {
        if let Some(PendingAction::Close(id)) = self.pending_action.take() {
            self.pending_action = Some(PendingAction::CloseWithReason(id, String::new()));
        }
    }

    pub fn reason_push(&mut self, c: char) {
        if let Some(PendingAction::CloseWithReason(_, ref mut reason)) = self.pending_action {
            reason.push(c);
        }
    }

    pub fn reason_backspace(&mut self) {
        if let Some(PendingAction::CloseWithReason(_, ref mut reason)) = self.pending_action {
            reason.pop();
        }
    }

    pub fn cancel_action(&mut self) {
        self.pending_action = None;
    }

    /// Execute the confirmed action asynchronously.
    pub fn confirm_action(&mut self) {
        match self.pending_action.take() {
            Some(PendingAction::Claim(id)) => {
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    match crate::beads::claim_task(&id).await {
                        Ok(_) => {
                            let _ = tx
                                .send(AppEvent::ActionCompleted(
                                    format!("✓ Claimed {}", id),
                                    true,
                                ))
                                .await;
                        }
                        Err(e) => {
                            let _ = tx
                                .send(AppEvent::ActionCompleted(format!("✗ {}", e), false))
                                .await;
                        }
                    }
                });
            }
            Some(PendingAction::Close(id)) => {
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    match crate::beads::close_task(&id, None).await {
                        Ok(unblocked) => {
                            let mut msg = format!("✓ Closed {}", id);
                            if !unblocked.is_empty() {
                                msg.push_str(&format!(" | Unblocked: {}", unblocked.join(", ")));
                            }
                            let _ = tx.send(AppEvent::ActionCompleted(msg, true)).await;
                        }
                        Err(e) => {
                            let _ = tx
                                .send(AppEvent::ActionCompleted(format!("✗ {}", e), false))
                                .await;
                        }
                    }
                });
            }
            Some(PendingAction::CloseWithReason(id, reason)) => {
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    match crate::beads::close_task(&id, Some(&reason)).await {
                        Ok(unblocked) => {
                            let mut msg = format!("✓ Closed {}", id);
                            if !unblocked.is_empty() {
                                msg.push_str(&format!(" | Unblocked: {}", unblocked.join(", ")));
                            }
                            let _ = tx.send(AppEvent::ActionCompleted(msg, true)).await;
                        }
                        Err(e) => {
                            let _ = tx
                                .send(AppEvent::ActionCompleted(format!("✗ {}", e), false))
                                .await;
                        }
                    }
                });
            }
            Some(PendingAction::Reopen(id)) => {
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    match crate::beads::reopen_task(&id).await {
                        Ok(_) => {
                            let _ = tx
                                .send(AppEvent::ActionCompleted(
                                    format!("✓ Reopened {}", id),
                                    true,
                                ))
                                .await;
                        }
                        Err(e) => {
                            let _ = tx
                                .send(AppEvent::ActionCompleted(format!("✗ {}", e), false))
                                .await;
                        }
                    }
                });
            }
            None => {}
        }
    }

    /// Clear action_message if it has been showing for more than 5 seconds.
    /// Also decrement action_message_ticks countdown (clears status_message).
    pub fn tick_action_message(&mut self) {
        if let Some((_, _, when)) = self.action_message {
            if when.elapsed().as_secs() >= 5 {
                self.action_message = None;
            }
        }
        if self.action_message_ticks > 0 {
            self.action_message_ticks -= 1;
            if self.action_message_ticks == 0 {
                self.status_message = None;
            }
        }
    }

    /// Reload all filter caches in parallel.
    pub fn trigger_refresh(&mut self) {
        self.loading = true;
        self.loads_done = 0;
        self.error = None;
        self.raw_cache = Default::default();
        self.visible_cache.clear();
        self.detail_cache.clear();
        self.comments_cache.clear();
        self.timeline_cache.clear();

        for &filter in &ALL_FILTERS {
            let tx = self.tx.clone();
            tokio::spawn(async move {
                let result = match filter {
                    ViewFilter::Ready => crate::beads::list_ready().await,
                    ViewFilter::InProgress => crate::beads::list_in_progress().await,
                    ViewFilter::Blocked => crate::beads::list_blocked().await,
                    ViewFilter::All => crate::beads::list_all().await,
                    ViewFilter::Stale => {
                        // Stale filter is populated via StaleDataLoaded event
                        Ok(Vec::new())
                    }
                };
                match result {
                    Ok(tasks) => {
                        let _ = tx.send(AppEvent::FilterLoaded(filter, tasks)).await;
                    }
                    Err(e) => {
                        let _ = tx.send(AppEvent::Error(e.to_string())).await;
                    }
                }
            });
        }

        // Refresh label cache on explicit refresh
        self.fetch_all_labels();

        // Refresh impact scores and critical path
        {
            let tx = self.tx.clone();
            tokio::spawn(async move {
                if let Ok((scores, cp_set)) = crate::beads::compute_impact_data().await {
                    let _ = tx.send(AppEvent::ImpactDataLoaded(scores, cp_set)).await;
                }
            });
        }

        // Fetch stale tasks and triage suggestions (ramiel-pjd.2)
        {
            let tx = self.tx.clone();
            tokio::spawn(async move {
                let client = crate::beads::BeadsClient::current_dir().unwrap();
                let stale = client.list_stale(7).await.unwrap_or_default();
                let suggestions = client.get_triage_suggestions().await.unwrap_or_default();
                let _ = tx.send(AppEvent::StaleDataLoaded(stale, suggestions)).await;
            });
        }

        // Invalidate velocity cache so it re-fetches on next view
        self.velocity_data = None;
        self.velocity_metrics = None;
        self.velocity_epics.clear();
        if self.view_mode == ViewMode::Velocity {
            self.fetch_velocity();
        }
    }

    pub fn fetch_detail(&mut self, id: String) {
        if let Some(cached) = self.detail_cache.get(&id) {
            self.detail = Some(cached.clone());
            return;
        }
        let tx = self.tx.clone();
        tokio::spawn(async move {
            match crate::beads::get_detail(&id).await {
                Ok(detail) => {
                    let _ = tx.send(AppEvent::DetailLoaded(Box::new(detail))).await;
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::Error(e.to_string())).await;
                }
            }
        });
    }

    // --- Create modal methods ---

    pub fn open_create_modal(&mut self) {
        self.mode = AppMode::Creating;
        self.create_form = Some(CreateForm::new(None));
    }

    pub fn open_create_modal_with_parent(&mut self) {
        let parent = self.selected_task().map(|t| t.id.clone());
        self.mode = AppMode::Creating;
        self.create_form = Some(CreateForm::new(parent));
    }

    pub fn close_create_modal(&mut self) {
        self.mode = AppMode::Browsing;
        self.create_form = None;
    }

    pub fn open_edit_modal(&mut self) {
        let detail = match &self.detail {
            Some(d) => d.clone(),
            None => return,
        };

        let issue_type_idx = detail.issue_type.as_deref()
            .and_then(|t| ISSUE_TYPES.iter().position(|&s| s == t))
            .unwrap_or(0);

        let priority_idx = detail.priority
            .map(|p| p.clamp(0, 4) as usize)
            .unwrap_or(DEFAULT_PRIORITY_IDX);

        let status_idx = STATUS_VALUES.iter()
            .position(|&s| s == detail.status.as_str())
            .unwrap_or(0);

        let parent = detail.parent.clone().unwrap_or_default();
        let labels = detail.labels.as_ref()
            .map(|ls| ls.join(", "))
            .unwrap_or_default();
        let description = detail.description.clone().unwrap_or_default();
        let assignee = detail.owner.clone().unwrap_or_default();

        let form = EditForm {
            task_id: detail.id.clone(),
            title: detail.title.clone(),
            title_cursor: detail.title.chars().count(),
            issue_type_idx,
            priority_idx,
            status_idx,
            parent: parent.clone(),
            parent_cursor: parent.chars().count(),
            labels: labels.clone(),
            labels_cursor: labels.chars().count(),
            description: description.clone(),
            desc_cursor: description.chars().count(),
            assignee: assignee.clone(),
            assignee_cursor: assignee.chars().count(),
            focused_field: EditField::Title,
            error: None,
            submitting: false,
            orig_title: detail.title.clone(),
            orig_issue_type_idx: issue_type_idx,
            orig_priority_idx: priority_idx,
            orig_status_idx: status_idx,
            orig_parent: parent,
            orig_labels: labels,
            orig_description: description,
            orig_assignee: assignee,
        };

        self.mode = AppMode::Editing;
        self.edit_form = Some(form);
    }

    pub fn close_edit_modal(&mut self) {
        self.mode = AppMode::Browsing;
        self.edit_form = None;
    }

    pub fn submit_edit_form(&mut self) {
        let form = match self.edit_form.as_ref() {
            Some(f) => f.clone(),
            None => return,
        };

        if form.title.trim().is_empty() {
            if let Some(ref mut f) = self.edit_form {
                f.error = Some("Title required".to_string());
                f.focused_field = EditField::Title;
            }
            return;
        }

        // Build diff — only include changed fields
        let title = if form.title.trim() != form.orig_title.trim() {
            Some(form.title.trim().to_string())
        } else {
            None
        };

        let issue_type = if form.issue_type_idx != form.orig_issue_type_idx {
            Some(ISSUE_TYPES[form.issue_type_idx].to_string())
        } else {
            None
        };

        let priority = if form.priority_idx != form.orig_priority_idx {
            Some(form.priority_idx as u8)
        } else {
            None
        };

        let status = if form.status_idx != form.orig_status_idx {
            Some(STATUS_VALUES[form.status_idx].to_string())
        } else {
            None
        };

        let parent = if form.parent.trim() != form.orig_parent.trim() {
            Some(form.parent.trim().to_string())
        } else {
            None
        };

        // Labels: compare as sorted sets
        let labels = {
            let mut new_set: Vec<&str> = form.labels.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
            let mut orig_set: Vec<&str> = form.orig_labels.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
            new_set.sort_unstable();
            orig_set.sort_unstable();
            if new_set != orig_set {
                let joined: Vec<String> = new_set.iter().map(|s| s.to_string()).collect();
                Some(joined)
            } else {
                None
            }
        };

        let description = if form.description != form.orig_description {
            Some(form.description.clone())
        } else {
            None
        };

        let assignee = if form.assignee.trim() != form.orig_assignee.trim() {
            Some(form.assignee.trim().to_string())
        } else {
            None
        };

        // Nothing changed — close silently with message
        if title.is_none() && issue_type.is_none() && priority.is_none() && status.is_none()
            && parent.is_none() && labels.is_none() && description.is_none() && assignee.is_none()
        {
            self.close_edit_modal();
            self.status_message = Some("No changes".to_string());
            return;
        }

        if let Some(ref mut f) = self.edit_form {
            f.submitting = true;
            f.error = None;
        }

        let task_id = form.task_id.clone();
        let tx = self.tx.clone();
        let params = crate::models::UpdateParams {
            title,
            priority,
            status,
            issue_type,
            parent,
            labels,
            description,
            assignee,
            notes: None,
        };

        tokio::spawn(async move {
            match crate::beads::update_task(&task_id, &params).await {
                Ok(()) => {
                    let _ = tx.send(AppEvent::TaskUpdated(task_id)).await;
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::UpdateFailed(e.to_string())).await;
                }
            }
        });
    }

    pub fn submit_create_form(&mut self) {
        let form = match self.create_form.as_ref() {
            Some(f) => f.clone(),
            None => return,
        };

        if form.title.trim().is_empty() {
            if let Some(ref mut f) = self.create_form {
                f.error = Some("Title required".to_string());
                f.focused_field = CreateField::Title;
            }
            return;
        }

        if let Some(ref mut f) = self.create_form {
            f.submitting = true;
            f.error = None;
        }

        let tx = self.tx.clone();
        let issue_type = ISSUE_TYPES[form.issue_type_idx].to_string();
        let priority = form.priority_idx as u8;
        let title = form.title.trim().to_string();
        let parent = if form.parent.trim().is_empty() {
            None
        } else {
            Some(form.parent.trim().to_string())
        };
        let labels = if form.labels.trim().is_empty() {
            None
        } else {
            Some(form.labels.trim().to_string())
        };
        let description = if form.description.trim().is_empty() {
            None
        } else {
            Some(form.description.clone())
        };

        tokio::spawn(async move {
            match crate::beads::create_task(
                &title,
                &issue_type,
                priority,
                parent.as_deref(),
                labels.as_deref(),
                description.as_deref(),
            )
            .await
            {
                Ok(id) => {
                    let _ = tx.send(AppEvent::TaskCreated(id)).await;
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::CreateFailed(e.to_string())).await;
                }
            }
        });
    }

    pub fn handle_event(&mut self, event: AppEvent) {
        match event {
            AppEvent::FilterLoaded(filter, tasks) => {
                self.raw_cache[filter.index()] = Some(tasks);
                self.loads_done += 1;
                if self.loads_done >= FILTER_COUNT {
                    self.loading = false;
                }
                if filter == self.filter {
                    self.recompute_visible();
                    if let Some(task) = self.selected_task() {
                        let id = task.id.clone();
                        self.fetch_detail(id);
                    }
                }
            }
            AppEvent::UserLoaded(user) => {
                self.current_user = Some(user);
            }
            AppEvent::DetailLoaded(detail) => {
                self.detail_cache.insert(detail.id.clone(), detail.clone());
                self.detail = Some(detail);
            }
            AppEvent::CommentsLoaded(task_id, comments) => {
                self.comments_cache.insert(task_id, comments);
            }
            AppEvent::CommentFailed(msg) => {
                self.comment_error = Some(msg);
            }
            AppEvent::CommentAdded(task_id) => {
                self.adding_comment = false;
                self.comment_input.clear();
                self.comment_error = None;
                self.message = Some("✓ Comment added".to_string());
                self.comments_cache.remove(&task_id);
                self.fetch_comments(task_id);
            }
            AppEvent::TimelineLoaded(task_id, entries) => {
                self.timeline_cache.insert(task_id, entries);
            }
            AppEvent::Error(msg) => {
                self.error = Some(msg);
            }
            AppEvent::ActionCompleted(msg, is_success) => {
                self.action_message = Some((msg.clone(), is_success, Instant::now()));
                self.status_message = Some(msg);
                self.action_message_ticks = 30;
                if is_success {
                    self.trigger_refresh();
                }
            }
            AppEvent::TaskClaimed(id) => {
                self.status_message = Some(format!("✓ Claimed {}", id));
                self.action_message_ticks = 30;
                self.trigger_refresh();
            }
            AppEvent::ClaimFailed(msg) => {
                self.error = Some(format!("Claim failed: {}", msg));
            }
            AppEvent::TaskClosed(unblocked) => {
                let msg = if unblocked.is_empty() {
                    "✓ Closed".to_string()
                } else {
                    format!("✓ Closed — unblocked: {}", unblocked.join(", "))
                };
                self.status_message = Some(msg);
                self.action_message_ticks = 50;
                self.trigger_refresh();
            }
            AppEvent::CloseFailed(msg) => {
                self.error = Some(format!("Close failed: {}", msg));
            }
            AppEvent::TaskReopened => {
                self.status_message = Some("✓ Reopened".to_string());
                self.action_message_ticks = 30;
                self.trigger_refresh();
            }
            AppEvent::ReopenFailed(msg) => {
                self.error = Some(format!("Reopen failed: {}", msg));
            }
            AppEvent::TaskCreated(id) => {
                self.mode = AppMode::Browsing;
                self.create_form = None;
                self.status_message = Some(format!("✓ Created {}", id));
                self.trigger_refresh();
            }
            AppEvent::CreateFailed(msg) => {
                if let Some(ref mut f) = self.create_form {
                    f.submitting = false;
                    f.error = Some(msg);
                }
            }
            AppEvent::AllLabelsLoaded(labels) => {
                self.all_labels = labels;
            }
            AppEvent::LabelAdded(task_id) => {
                self.message = Some(format!("✓ Label added to {}", task_id));
                // Invalidate detail cache so we re-fetch fresh labels
                self.detail_cache.remove(&task_id);
                self.detail = None;
                // Invalidate the task list cache so label data is refreshed
                self.raw_cache = Default::default();
                self.loads_done = 0;
                self.loading = true;
                self.trigger_refresh();
            }
            AppEvent::LabelRemoved(task_id) => {
                self.message = Some(format!("✓ Label removed from {}", task_id));
                self.detail_cache.remove(&task_id);
                self.detail = None;
                self.raw_cache = Default::default();
                self.loads_done = 0;
                self.loading = true;
                self.trigger_refresh();
            }
            AppEvent::LabelFailed(msg) => {
                self.error = Some(format!("Label error: {}", msg));
            }
            AppEvent::PresetsLoaded(presets) => {
                self.presets = presets;
            }
            AppEvent::ImpactDataLoaded(scores, cp_set) => {
                self.impact_scores = scores;
                self.critical_path_set = cp_set;
                // Re-sort if currently using impact sort
                if self.sort_field == SortField::Impact {
                    self.recompute_visible();
                }
            }
            AppEvent::StaleDataLoaded(stale_list, suggestions) => {
                // Build stale tasks as Task objects for the STALE filter view
                let stale_as_tasks: Vec<Task> = stale_list.iter().map(|s| Task {
                    id: s.id.clone(),
                    title: s.title.clone(),
                    status: s.status.clone(),
                    priority: s.priority,
                    issue_type: s.issue_type.clone(),
                    owner: s.owner.clone(),
                    parent: None,
                    labels: None,
                    due: None,
                    created_at: None,
                    updated_at: Some(s.last_activity_date.clone()),
                }).collect();
                self.raw_cache[ViewFilter::Stale.index()] = Some(stale_as_tasks);
                self.stale_tasks = stale_list.into_iter().map(|s| (s.id.clone(), s)).collect();
                self.triage_suggestions = suggestions.into_iter().map(|s| (s.task_id.clone(), s)).collect();
                if self.filter == ViewFilter::Stale {
                    self.recompute_visible();
                }
            }
            AppEvent::TaskUpdated(id) => {
                self.mode = AppMode::Browsing;
                self.edit_form = None;
                self.status_message = Some(format!("✓ Updated {}", id));
                self.detail_cache.remove(&id);
                self.detail = None;
                self.trigger_refresh();
            }
            AppEvent::UpdateFailed(msg) => {
                if let Some(ref mut f) = self.edit_form {
                    f.submitting = false;
                    f.error = Some(msg);
                }
            }
            AppEvent::VelocityLoaded(data, metrics, epics) => {
                self.velocity_data = Some(data);
                self.velocity_metrics = Some(metrics);
                self.velocity_epics = epics;
                self.velocity_loading = false;
            }
        }
    }
}

/// Parse a priority filter string like "0", "1", "0-1", "0-2" into a PriorityFilter.
fn parse_priority_filter(s: &str) -> Option<PriorityFilter> {
    if s.contains('-') {
        let parts: Vec<&str> = s.splitn(2, '-').collect();
        if parts.len() == 2 {
            let lo = parts[0].parse::<u8>().ok()?;
            let hi = parts[1].parse::<u8>().ok()?;
            Some(PriorityFilter::Range(lo, hi))
        } else {
            None
        }
    } else {
        s.parse::<u8>().ok().map(PriorityFilter::Exact)
    }
}
