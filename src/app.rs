use std::collections::{HashMap, HashSet};
use tokio::sync::mpsc;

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
            tx,
            rx,
        }
    }

    /// Tasks for the current filter (unfiltered).
    pub fn current_tasks(&self) -> &[Task] {
        self.cache[self.filter.index()]
            .as_deref()
            .unwrap_or(&[])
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
        self.cache[ViewFilter::Blocked.index()]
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
        self.selected_idx = 0;
        self.detail = None;
        self.detail_scroll = 0;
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
                self.trigger_refresh();
            }
            AppEvent::CreateFailed(msg) => {
                if let Some(ref mut f) = self.create_form {
                    f.submitting = false;
                    f.error = Some(msg);
                }
            }
        }
    }
}
