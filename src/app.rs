use std::collections::{HashMap, HashSet};
use tokio::sync::mpsc;

use crate::models::{Comment, Task, TaskDetail};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Focus {
    List,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewMode {
    Detail,
    Graph,
    Comments,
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

pub enum AppEvent {
    FilterLoaded(ViewFilter, Vec<Task>),
    DetailLoaded(Box<TaskDetail>),
    CommentsLoaded(String, Vec<Comment>),
    CommentAdded(String),
    CommentFailed(String),
    Error(String),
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

    // Tree expansion state
    pub expanded: HashSet<String>,

    // Comments state
    pub comments_cache: HashMap<String, Vec<Comment>>,
    pub adding_comment: bool,
    pub comment_input: String,
    pub comment_error: Option<String>,
    pub message: Option<String>,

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
            expanded: HashSet::new(),
            comments_cache: HashMap::new(),
            adding_comment: false,
            comment_input: String::new(),
            comment_error: None,
            message: None,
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
            ViewMode::Comments => ViewMode::Detail,
        };
        self.detail_scroll = 0;
    }

    pub fn toggle_comments(&mut self) {
        if self.view_mode == ViewMode::Comments {
            self.view_mode = ViewMode::Detail;
        } else {
            self.view_mode = ViewMode::Comments;
            self.detail_scroll = 0;
            let id = self.selected_task().map(|t| t.id.clone());
            if let Some(id) = id {
                self.fetch_comments(id);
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

    /// Reload all filter caches in parallel.
    pub fn trigger_refresh(&mut self) {
        self.loading = true;
        self.loads_done = 0;
        self.error = None;
        self.cache = Default::default();
        self.detail_cache.clear();
        self.comments_cache.clear();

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
                // Remove cache entry to force re-fetch
                self.comments_cache.remove(&task_id);
                self.fetch_comments(task_id);
            }
            AppEvent::Error(msg) => {
                self.error = Some(msg);
            }
        }
    }
}
