use std::collections::{HashMap, HashSet};
use tokio::sync::mpsc;
use serde::{Deserialize, Serialize};

use crate::models::{Comment, HistoryEntry, Task, TaskDetail, TimelineEntry};

pub const ISSUE_TYPES: &[&str] = &["task", "bug", "feature", "chore", "epic", "decision"];
pub const PRIORITIES: &[&str] = &["P0", "P1", "P2", "P3", "P4"];
pub const DEFAULT_PRIORITY_IDX: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Focus {
    List,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppMode {
    Browsing,
    Creating,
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

// --- Advanced filtering / sorting enums (bdview-1yh) ---

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum SortField {
    Priority,
    Created,
    Updated,
    Title,
    Id,
}

impl SortField {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Priority => "PRI",
            Self::Created => "CRE",
            Self::Updated => "UPD",
            Self::Title => "TTL",
            Self::Id => "ID",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            Self::Priority => Self::Created,
            Self::Created => Self::Updated,
            Self::Updated => Self::Title,
            Self::Title => Self::Id,
            Self::Id => Self::Priority,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum PriorityFilter {
    Exact(u8),
    Range(u8, u8),
}

impl PriorityFilter {
    pub fn label(&self) -> String {
        match self {
            Self::Exact(p) => format!("P{}", p),
            Self::Range(_lo, hi) => format!("≤P{}", hi),
        }
    }

    /// Returns next filter, or None to reset back to "all".
    pub fn next(&self) -> Option<Self> {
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

    pub fn matches(&self, priority: Option<i64>) -> bool {
        match (self, priority) {
            (Self::Exact(p), Some(task_p)) => task_p == *p as i64,
            (Self::Range(lo, hi), Some(task_p)) => {
                task_p >= *lo as i64 && task_p <= *hi as i64
            }
            _ => false,
        }
    }
}

// --- Lifecycle action pending confirmation (bdview-1yh) ---
// Single-arg tuple variants so that `PendingAction::Claim`, `PendingAction::Close`,
// and `PendingAction::Reopen` work as `fn(String) -> PendingAction` function pointers.

pub enum PendingAction {
    Claim(String),                  // task_id — confirm prompt
    Close(String),                  // task_id — confirm prompt (no reason)
    CloseWithReason(String, String), // (task_id, current_reason_input)
    Reopen(String),                 // task_id — confirm prompt
}

// --- Filter presets (bdview-cb9) ---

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

// --- Create modal ---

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
    TimelineLoaded(String, Vec<TimelineEntry>),
    Error(String),
    TaskCreated(String),
    CreateFailed(String),
    // bdview-1yh: lifecycle actions
    UserLoaded(String),
    TaskClaimed(String),
    ClaimFailed(String),
    TaskClosed(Vec<String>),
    CloseFailed(String),
    TaskReopened,
    ReopenFailed(String),
    // bdview-cb9: presets
    PresetsLoaded(Vec<FilterPreset>),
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
    // Per-filter caches — loaded once at startup, only replaced on 'R'
    pub cache: [Option<Vec<Task>>; FILTER_COUNT],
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

    // App mode (browsing vs creating)
    pub mode: AppMode,
    pub create_form: Option<CreateForm>,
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

    // bdview-1yh: advanced filtering / sorting
    pub sort_field: SortField,
    pub sort_ascending: bool,
    pub priority_filter: Option<PriorityFilter>,
    pub type_filter: Option<String>,
    pub my_tasks: bool,
    pub overdue_only: bool,
    pub current_user: Option<String>,

    // bdview-1yh: lifecycle actions
    pub pending_action: Option<PendingAction>,
    /// Ticks remaining before auto-clearing status_message (0 = keep forever)
    pub action_message_ticks: u8,

    // bdview-cb9: filter presets
    pub presets: Vec<FilterPreset>,
    pub active_preset: Option<String>,
    pub preset_input: Option<PresetInput>,
    pub show_preset_picker: bool,
    pub preset_picker_idx: usize,

    // Channels
    pub tx: mpsc::Sender<AppEvent>,
    pub rx: mpsc::Receiver<AppEvent>,
}

impl App {
    pub fn new(tx: mpsc::Sender<AppEvent>, rx: mpsc::Receiver<AppEvent>) -> Self {
        Self {
            cache: Default::default(),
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
            mode: AppMode::Browsing,
            create_form: None,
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
            sort_field: SortField::Priority,
            sort_ascending: true,
            priority_filter: None,
            type_filter: None,
            my_tasks: false,
            overdue_only: false,
            current_user: None,
            pending_action: None,
            action_message_ticks: 0,
            presets: Vec::new(),
            active_preset: None,
            preset_input: None,
            show_preset_picker: false,
            preset_picker_idx: 0,
            tx,
            rx,
        }
    }

    // --- Task access ---

    /// Raw tasks for the current status filter (no advanced filtering).
    fn base_tasks(&self) -> &[Task] {
        self.cache[self.filter.index()]
            .as_deref()
            .unwrap_or(&[])
    }

    /// Raw count before advanced filters — used by header for the [shown/visible/raw] display.
    pub fn raw_task_count(&self) -> usize {
        self.base_tasks().len()
    }

    /// Tasks after applying advanced filters (priority, type, my_tasks, overdue) and sort.
    /// This is what the task list and tree work with.
    pub fn current_tasks(&self) -> Vec<Task> {
        let base = self.base_tasks();
        let mut tasks: Vec<Task> = base
            .iter()
            .filter(|t| self.passes_advanced_filters(t))
            .cloned()
            .collect();

        tasks.sort_by(|a, b| {
            let ord = match self.sort_field {
                SortField::Priority => a
                    .priority
                    .unwrap_or(i64::MAX)
                    .cmp(&b.priority.unwrap_or(i64::MAX)),
                SortField::Created => a
                    .created_at
                    .as_deref()
                    .unwrap_or("")
                    .cmp(b.created_at.as_deref().unwrap_or("")),
                SortField::Updated => a
                    .updated_at
                    .as_deref()
                    .unwrap_or("")
                    .cmp(b.updated_at.as_deref().unwrap_or("")),
                SortField::Title => a.title.to_lowercase().cmp(&b.title.to_lowercase()),
                SortField::Id => a.id.cmp(&b.id),
            };
            if self.sort_ascending { ord } else { ord.reverse() }
        });

        tasks
    }

    fn passes_advanced_filters(&self, task: &Task) -> bool {
        // Priority filter
        if let Some(ref pf) = self.priority_filter {
            if !pf.matches(task.priority) {
                return false;
            }
        }
        // Type filter
        if let Some(ref tf) = self.type_filter {
            match &task.issue_type {
                Some(t) => {
                    if t.to_lowercase() != tf.to_lowercase() {
                        return false;
                    }
                }
                None => return false,
            }
        }
        // My-tasks filter
        if self.my_tasks {
            if let Some(ref user) = self.current_user {
                match &task.owner {
                    Some(owner) => {
                        if owner != user {
                            return false;
                        }
                    }
                    None => return false,
                }
            }
        }
        // Overdue filter
        if self.overdue_only {
            if task.status == "closed" {
                return false;
            }
            match &task.due {
                Some(due_str) => {
                    match chrono::DateTime::parse_from_rfc3339(due_str) {
                        Ok(due_dt) => {
                            if due_dt > chrono::Utc::now() {
                                return false; // not yet overdue
                            }
                        }
                        Err(_) => return false,
                    }
                }
                None => return false,
            }
        }
        true
    }

    /// Whether any advanced filter or non-default sort is active.
    pub fn has_active_filters(&self) -> bool {
        self.priority_filter.is_some()
            || self.type_filter.is_some()
            || self.my_tasks
            || self.overdue_only
            || self.sort_field != SortField::Priority
            || !self.sort_ascending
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
        let id_to_idx: HashMap<String, usize> = tasks
            .iter()
            .enumerate()
            .map(|(i, t)| (t.id.clone(), i))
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

    pub fn selected_task(&self) -> Option<Task> {
        let tasks = self.current_tasks();
        let items = self.tree_items();
        items
            .get(self.selected_idx)
            .and_then(|item| tasks.get(item.task_idx).cloned())
    }

    /// Set of task IDs that appear in the Blocked filter cache.
    pub fn blocked_ids(&self) -> HashSet<String> {
        self.cache[ViewFilter::Blocked.index()]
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

    // --- Navigation ---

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
        let tasks = self.current_tasks();
        let items = self.tree_items();
        if let Some(item) = items.get(self.selected_idx) {
            if item.has_children {
                if let Some(task) = tasks.get(item.task_idx) {
                    let id = task.id.clone();
                    if self.expanded.contains(&id) {
                        self.expanded.remove(&id);
                    } else {
                        self.expanded.insert(id);
                    }
                }
            }
        }
    }

    /// Switch status filter — uses cached data, no fetch.
    pub fn cycle_filter(&mut self) {
        self.filter = self.filter.next();
        self.selected_idx = 0;
        self.detail = None;
        self.detail_scroll = 0;
        self.active_preset = None;
        if let Some(task) = self.selected_task() {
            let id = task.id.clone();
            self.fetch_detail(id);
        }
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

    // --- Advanced filter / sort controls (bdview-1yh) ---

    pub fn cycle_sort(&mut self) {
        self.sort_field = self.sort_field.next();
        self.active_preset = None;
        self.selected_idx = 0;
        self.detail = None;
    }

    pub fn reverse_sort(&mut self) {
        self.sort_ascending = !self.sort_ascending;
        self.active_preset = None;
        self.selected_idx = 0;
        self.detail = None;
    }

    pub fn cycle_priority_filter(&mut self) {
        self.priority_filter = match self.priority_filter {
            None => Some(PriorityFilter::Exact(0)),
            Some(pf) => pf.next(),
        };
        self.active_preset = None;
        self.selected_idx = 0;
        self.detail = None;
    }

    pub fn cycle_type_filter(&mut self) {
        const TYPES: &[&str] = &["bug", "task", "feature", "epic", "chore", "decision"];
        self.type_filter = match &self.type_filter {
            None => Some(TYPES[0].to_string()),
            Some(current) => {
                let idx = TYPES.iter().position(|&t| t == current.as_str());
                match idx {
                    Some(i) if i + 1 < TYPES.len() => Some(TYPES[i + 1].to_string()),
                    _ => None,
                }
            }
        };
        self.active_preset = None;
        self.selected_idx = 0;
        self.detail = None;
    }

    pub fn toggle_my_tasks(&mut self) {
        self.my_tasks = !self.my_tasks;
        self.active_preset = None;
        self.selected_idx = 0;
        self.detail = None;
    }

    pub fn toggle_overdue(&mut self) {
        self.overdue_only = !self.overdue_only;
        self.active_preset = None;
        self.selected_idx = 0;
        self.detail = None;
    }

    /// Reset all advanced filters and sort to defaults; clear active preset.
    pub fn reset_filters(&mut self) {
        self.priority_filter = None;
        self.type_filter = None;
        self.my_tasks = false;
        self.overdue_only = false;
        self.sort_field = SortField::Priority;
        self.sort_ascending = true;
        self.active_preset = None;
        self.selected_idx = 0;
        self.detail = None;
        self.detail_scroll = 0;
    }

    // --- Lifecycle actions (bdview-1yh) ---

    /// Begin a lifecycle action. `make` is a PendingAction tuple-variant constructor
    /// used as `fn(String) -> PendingAction`, e.g. `PendingAction::Claim`.
    pub fn initiate_action(&mut self, make: fn(String) -> PendingAction) {
        if let Some(task) = self.selected_task() {
            self.pending_action = Some(make(task.id.clone()));
            self.error = None;
        }
    }

    pub fn confirm_action(&mut self) {
        let action = match self.pending_action.take() {
            Some(a) => a,
            None => return,
        };
        let tx = self.tx.clone();
        match action {
            PendingAction::Claim(id) => {
                tokio::spawn(async move {
                    match crate::beads::claim_task(&id).await {
                        Ok(()) => {
                            let _ = tx.send(AppEvent::TaskClaimed(id)).await;
                        }
                        Err(e) => {
                            let _ = tx.send(AppEvent::ClaimFailed(e.to_string())).await;
                        }
                    }
                });
            }
            PendingAction::Close(id) => {
                tokio::spawn(async move {
                    match crate::beads::close_task(&id, None).await {
                        Ok(unblocked) => {
                            let _ = tx.send(AppEvent::TaskClosed(unblocked)).await;
                        }
                        Err(e) => {
                            let _ = tx.send(AppEvent::CloseFailed(e.to_string())).await;
                        }
                    }
                });
            }
            PendingAction::CloseWithReason(id, reason) => {
                let reason = if reason.trim().is_empty() {
                    None
                } else {
                    Some(reason)
                };
                tokio::spawn(async move {
                    match crate::beads::close_task(&id, reason.as_deref()).await {
                        Ok(unblocked) => {
                            let _ = tx.send(AppEvent::TaskClosed(unblocked)).await;
                        }
                        Err(e) => {
                            let _ = tx.send(AppEvent::CloseFailed(e.to_string())).await;
                        }
                    }
                });
            }
            PendingAction::Reopen(id) => {
                tokio::spawn(async move {
                    match crate::beads::reopen_task(&id).await {
                        Ok(()) => {
                            let _ = tx.send(AppEvent::TaskReopened).await;
                        }
                        Err(e) => {
                            let _ = tx.send(AppEvent::ReopenFailed(e.to_string())).await;
                        }
                    }
                });
            }
        }
    }

    pub fn cancel_action(&mut self) {
        self.pending_action = None;
    }

    /// Transition Close → CloseWithReason (start typing a reason).
    pub fn start_reason_input(&mut self) {
        if let Some(PendingAction::Close(id)) = self.pending_action.take() {
            self.pending_action = Some(PendingAction::CloseWithReason(id, String::new()));
        }
    }

    pub fn reason_push(&mut self, c: char) {
        if let Some(PendingAction::CloseWithReason(_, ref mut input)) = self.pending_action {
            input.push(c);
        }
    }

    pub fn reason_backspace(&mut self) {
        if let Some(PendingAction::CloseWithReason(_, ref mut input)) = self.pending_action {
            input.pop();
        }
    }

    /// Auto-clear status_message after a countdown (called each tick).
    pub fn tick_action_message(&mut self) {
        if self.action_message_ticks > 0 {
            self.action_message_ticks -= 1;
            if self.action_message_ticks == 0 {
                self.status_message = None;
            }
        }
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

    // --- Async fetch ---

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

    /// Reload all filter caches in parallel.
    pub fn trigger_refresh(&mut self) {
        self.loading = true;
        self.loads_done = 0;
        self.error = None;
        self.cache = Default::default();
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

    // --- Create modal ---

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

    // --- Event handling ---

    pub fn handle_event(&mut self, event: AppEvent) {
        match event {
            AppEvent::FilterLoaded(filter, tasks) => {
                self.cache[filter.index()] = Some(tasks);
                self.loads_done += 1;
                if self.loads_done >= FILTER_COUNT {
                    self.loading = false;
                }
                if filter == self.filter {
                    let count = self.tree_items().len();
                    if self.selected_idx >= count && count > 0 {
                        self.selected_idx = count - 1;
                    }
                    if let Some(task) = self.selected_task() {
                        let id = task.id.clone();
                        self.fetch_detail(id);
                    }
                }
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
            AppEvent::TaskCreated(id) => {
                self.mode = AppMode::Browsing;
                self.create_form = None;
                self.status_message = Some(format!("✓ Created {}", id));
                self.action_message_ticks = 30;
                self.trigger_refresh();
            }
            AppEvent::CreateFailed(msg) => {
                if let Some(ref mut f) = self.create_form {
                    f.submitting = false;
                    f.error = Some(msg);
                }
            }
            AppEvent::UserLoaded(user) => {
                self.current_user = Some(user);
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
            AppEvent::PresetsLoaded(presets) => {
                self.presets = presets;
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
