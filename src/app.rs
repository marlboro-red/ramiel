use std::collections::{HashMap, HashSet};
use std::time::Instant;
use tokio::sync::mpsc;
use chrono::{NaiveDate, Utc};

use crate::models::{Comment, HistoryEntry, Task, TaskDetail, TimelineEntry};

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
}

#[derive(Debug, Clone, PartialEq, Eq, Copy, Hash)]
pub enum ViewFilter {
    Ready,
    InProgress,
    Blocked,
    All,
}

impl ViewFilter {
    pub fn next(self) -> Self {
        match self {
            Self::Ready => Self::InProgress,
            Self::InProgress => Self::Blocked,
            Self::Blocked => Self::All,
            Self::All => Self::Ready,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ready => "READY",
            Self::InProgress => "PROG",
            Self::Blocked => "BLOCKED",
            Self::All => "ALL",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Ready => 0,
            Self::InProgress => 1,
            Self::Blocked => 2,
            Self::All => 3,
        }
    }
}

const FILTER_COUNT: usize = 4;
const ALL_FILTERS: [ViewFilter; FILTER_COUNT] = [
    ViewFilter::Ready,
    ViewFilter::InProgress,
    ViewFilter::Blocked,
    ViewFilter::All,
];

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum SortField {
    Priority,
    Created,
    Updated,
    Title,
    Id,
}

impl SortField {
    pub fn next(self) -> Self {
        match self {
            Self::Priority => Self::Created,
            Self::Created => Self::Updated,
            Self::Updated => Self::Title,
            Self::Title => Self::Id,
            Self::Id => Self::Priority,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Priority => "PRI",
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
    UpTo(u8),
}

impl PriorityFilter {
    pub fn label(self) -> String {
        match self {
            Self::Exact(n) => format!("P{}", n),
            Self::UpTo(n) => format!("≤P{}", n),
        }
    }

    pub fn matches(self, priority: Option<i64>) -> bool {
        match self {
            Self::Exact(n) => priority == Some(n as i64),
            Self::UpTo(n) => priority.map_or(false, |p| p <= n as i64),
        }
    }
}

pub fn next_priority_filter(current: Option<PriorityFilter>) -> Option<PriorityFilter> {
    match current {
        None => Some(PriorityFilter::Exact(0)),
        Some(PriorityFilter::Exact(0)) => Some(PriorityFilter::Exact(1)),
        Some(PriorityFilter::Exact(1)) => Some(PriorityFilter::Exact(2)),
        Some(PriorityFilter::Exact(2)) => Some(PriorityFilter::Exact(3)),
        Some(PriorityFilter::Exact(3)) => Some(PriorityFilter::Exact(4)),
        Some(PriorityFilter::Exact(4)) => Some(PriorityFilter::UpTo(1)),
        Some(PriorityFilter::UpTo(1)) => Some(PriorityFilter::UpTo(2)),
        Some(PriorityFilter::UpTo(2)) => None,
        Some(_) => None,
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

pub enum AppEvent {
    FilterLoaded(ViewFilter, Vec<Task>),
    DetailLoaded(Box<TaskDetail>),
    CommentsLoaded(String, Vec<Comment>),
    CommentAdded(String),
    CommentFailed(String),
    Error(String),
    TaskCreated(String),
    CreateFailed(String),
    TaskUpdated(String),    // task id
    UpdateFailed(String),   // error message
    ActionCompleted(String, bool), // (message, is_success)
    UserLoaded(String),
    TimelineLoaded(String, Vec<TimelineEntry>),
}

#[derive(Debug, Clone)]
pub enum PendingAction {
    Claim(String, String),               // (id, title)
    Close(String, String),               // (id, title)
    CloseWithReason(String, String, String), // (id, title, reason_text)
    Reopen(String, String),              // (id, title)
}

/// A single visible row in the tree list.
#[derive(Debug, Clone)]
pub struct TreeItem {
    pub task_idx: usize,     // index into current_tasks()
    pub depth: usize,
    pub has_children: bool,
    pub is_expanded: bool,
}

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
    fn recompute_visible(&mut self) {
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
            true
        }).collect();

        visible.sort_by(|a, b| {
            let ord = match sort_field {
                SortField::Priority => {
                    let pa = a.priority.unwrap_or(999);
                    let pb = b.priority.unwrap_or(999);
                    pa.cmp(&pb)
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
        // Roots are pushed in reverse so they come out in forward order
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
    pub fn blocked_ids(&self) -> HashSet<&str> {
        self.raw_cache[ViewFilter::Blocked.index()]
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .map(|t| t.id.as_str())
            .collect()
    }

    /// Display status for a task — cross-references blocked cache so
    /// blocked tasks show correctly in every filter view.
    pub fn display_status<'a>(&self, task: &'a Task) -> &'a str {
        if task.status == "open" && self.blocked_ids().contains(task.id.as_str()) {
            "blocked"
        } else {
            &task.status
        }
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
        }
    }

    pub fn move_up(&mut self) {
        if self.selected_idx > 0 {
            self.selected_idx -= 1;
            self.detail = None;
            self.detail_scroll = 0;
        }
    }

    pub fn jump_top(&mut self) {
        if self.selected_idx != 0 {
            self.selected_idx = 0;
            self.detail = None;
            self.detail_scroll = 0;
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
        if let Some(task) = self.selected_task() {
            let id = task.id.clone();
            self.fetch_detail(id);
        }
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
        self.priority_filter = next_priority_filter(self.priority_filter);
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
        self.sort_field = SortField::Priority;
        self.sort_ascending = true;
        self.recompute_visible();
    }

    pub fn has_active_filters(&self) -> bool {
        self.priority_filter.is_some()
            || self.type_filter.is_some()
            || self.my_tasks
            || self.overdue_only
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
            ViewMode::Comments | ViewMode::Timeline => ViewMode::Detail,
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


    // ── Lifecycle action helpers ──────────────────────────────────────────

    /// Initiate a claim, close, or reopen confirmation for the selected task.
    pub fn initiate_action(&mut self, make_action: impl FnOnce(String, String) -> PendingAction) {
        if let Some(task) = self.selected_task() {
            let id = task.id.clone();
            let title = task.title.clone();
            self.pending_action = Some(make_action(id, title));
            self.action_message = None;
        }
    }

    /// Switch Close → CloseWithReason to start reason text entry.
    pub fn start_reason_input(&mut self) {
        if let Some(PendingAction::Close(id, title)) = self.pending_action.take() {
            self.pending_action = Some(PendingAction::CloseWithReason(id, title, String::new()));
        }
    }

    pub fn reason_push(&mut self, c: char) {
        if let Some(PendingAction::CloseWithReason(_, _, ref mut reason)) = self.pending_action {
            reason.push(c);
        }
    }

    pub fn reason_backspace(&mut self) {
        if let Some(PendingAction::CloseWithReason(_, _, ref mut reason)) = self.pending_action {
            reason.pop();
        }
    }

    pub fn cancel_action(&mut self) {
        self.pending_action = None;
    }

    /// Execute the confirmed action asynchronously.
    pub fn confirm_action(&mut self) {
        match self.pending_action.take() {
            Some(PendingAction::Claim(id, _)) => {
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
            Some(PendingAction::Close(id, _)) => {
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
            Some(PendingAction::CloseWithReason(id, _, reason)) => {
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
            Some(PendingAction::Reopen(id, _)) => {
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
    pub fn tick_action_message(&mut self) {
        if let Some((_, _, when)) = self.action_message {
            if when.elapsed().as_secs() >= 5 {
                self.action_message = None;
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
                self.action_message = Some((msg, is_success, Instant::now()));
                if is_success {
                    self.trigger_refresh();
                }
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
        }
    }
}
