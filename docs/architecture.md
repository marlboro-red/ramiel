# Architecture Overview

Ramiel is a Rust application that provides two binaries on top of the Beads issue tracking framework.

## System Diagram

```
┌───────────────────────────────────────────────────┐
│                   Ramiel                          │
│                                                   │
│  ┌─────────────┐          ┌──────────────────┐   │
│  │  ramiel TUI  │          │  ramiel-web API   │   │
│  │  (ratatui)   │          │  (axum + WS)      │   │
│  └──────┬───────┘          └────────┬──────────┘   │
│         │                           │              │
│  ┌──────┴───────────────────────────┴──────────┐   │
│  │            BeadsClient (bd CLI wrapper)       │   │
│  └──────────────────────┬───────────────────────┘   │
│                         │                           │
│  ┌──────────────────────┴───────────────────────┐   │
│  │  Critical Path Engine  │  Impact Scoring      │   │
│  │  (graph algorithms)    │  (fan-out BFS)        │   │
│  └───────────────────────────────────────────────┘   │
└───────────────────────┬───────────────────────────┘
                        │ spawns `bd` CLI
                        ▼
              ┌──────────────────┐
              │   Beads (bd)     │
              │   Issue DB       │
              └──────────────────┘
```

## Binaries

### `ramiel` (TUI)

**Entry point:** `src/main.rs`

A terminal application using [ratatui](https://ratatui.rs) and crossterm. The event loop runs on a 200ms tick:

1. Poll for terminal events (key presses, resize)
2. Dispatch key events based on current `AppMode`
3. Render the UI frame

**Modes:**
- `Browsing` — main list + detail navigation
- `Creating` — modal form for new tasks
- `Editing` — modal form for editing existing tasks

### `ramiel-web` (Web Server)

**Entry point:** `src/web/main.rs`

An [axum](https://github.com/tokio-rs/axum) HTTP server that exposes REST endpoints and a WebSocket for real-time updates. A background poller checks for task changes every 5 seconds and broadcasts updates to connected WebSocket clients.

**CLI flags:**
- `-p, --port <PORT>` — listen port (default: `7654`)
- `-d, --dir <DIR>` — working directory for `bd` commands (default: `.`)

## Module Structure

```
src/
├── main.rs              TUI entry point, event loop, key dispatch
├── app.rs               Application state, business logic, filtering
├── lib.rs               Public module re-exports
├── models.rs            Data types: Task, TaskDetail, Comment, RankedTask, etc.
├── beads.rs             BeadsClient — wraps `bd` CLI commands
├── config.rs            Preset configuration (load/save TOML)
├── critical_path.rs     Dependency graph, impact scores, bottleneck detection
├── impact.rs            Alternative impact scoring (used by web layer)
│
├── ui/
│   ├── mod.rs           Main UI coordinator — lays out panes
│   ├── header.rs        Top bar: filter state, search, issue counts
│   ├── task_list.rs     Left pane: scrollable task list with status icons
│   ├── detail.rs        Right pane: task fields, description, dependencies
│   ├── comments.rs      Comment list view
│   ├── timeline.rs      Activity timeline view
│   ├── graph.rs         ASCII dependency graph in terminal
│   ├── create_modal.rs  New task form overlay
│   ├── edit_modal.rs    Edit task form overlay
│   ├── label_popup.rs   Label add/remove popup with autocomplete
│   ├── preset_picker.rs Preset selection list
│   ├── status_bar.rs    Bottom bar: keybinding hints, status messages
│   └── theme.rs         Color and styling constants
│
└── web/
    ├── main.rs          Server entry point, CLI arg parsing
    ├── server.rs        Route definitions, request handlers
    └── bd.rs            Web-layer Beads wrapper (async, JSON responses)
```

## Key Data Flow

### Task Loading (TUI)

```
App::refresh()
  → BeadsClient::list_tasks()
    → spawns `bd list --json`
    → parses Vec<Task>
  → App::apply_filters()
    → status filter, priority filter, type filter, label filter,
      search string, my-tasks-only, overdue
  → App::apply_sort()
    → sort by SortField (Priority, Impact, Created, Updated, Title, Id)
  → builds visible[] index list
  → loads TaskDetail for selected task
```

### Task Loading (Web)

```
GET /api/tasks
  → bd::list_tasks(dir, status_filter, label_filter)
    → spawns `bd list --json [filters]`
    → returns JSON array

GET /api/tasks/{id}
  → bd::show_task(dir, id)
    → spawns `bd show {id} --json`
    → enriches with dependency details
    → returns JSON object
```

### Impact Scoring

```
DepGraph::from_tasks(tasks, details)
  → builds adjacency lists (dependents, blockers)
  → compute_impact_scores()
    → for each task: BFS over dependents
    → score = Σ priority_weight(descendant)
    → weights: P0=16, P1=8, P2=4, P3=2, P4=1
  → compute_critical_path()
    → Kahn's algorithm (topological sort)
    → longest-path dynamic programming
  → compute_bottlenecks()
    → rank by impact score descending
```

### WebSocket Updates

```
Background poller (5s interval)
  → bd list --json
  → diff against previous snapshot
  → for each change:
    → broadcast {type: "task_updated", id: "..."} to all WS clients
```

## Beads Client Layer

`src/beads.rs` wraps the `bd` CLI tool. Every Beads operation spawns a subprocess:

| Method | CLI Command |
|--------|-------------|
| `list_tasks()` | `bd list --json` |
| `show_task(id)` | `bd show {id} --json` |
| `create_task(...)` | `bd create "title" -t type -p priority ...` |
| `update_task(id, ...)` | `bd update {id} --field value ...` |
| `claim_task(id)` | `bd update {id} --claim` |
| `close_task(id, reason)` | `bd close {id} --reason "..."` |
| `reopen_task(id)` | `bd reopen {id}` |
| `add_comment(id, body)` | `bd comment {id} "body"` |
| `add_label(id, label)` | `bd label {id} add "label"` |
| `remove_label(id, label)` | `bd label {id} remove "label"` |
| `list_labels()` | `bd label --list` |
| `add_dep(id, target, type)` | `bd dep {id} add {target} --type {type}` |
| `remove_dep(id, target)` | `bd dep {id} remove {target}` |
| `search(query)` | `bd search "query" --json` |
| `query(expr)` | `bd query "expr" --json` |

## Configuration

Presets are stored at `~/.config/ramiel/presets.toml` and managed by `src/config.rs`. Each preset captures the full filter state (status, priority, type, labels, assignee, sort) so users can quickly switch between views.
