# Ramiel

Ramiel is an AI-native issue tracker and task prioritization system built on the [Beads](https://github.com/anthropics/beads) framework. It provides both a **terminal UI (TUI)** and a **web API server** for managing, filtering, and prioritizing tasks with dependency-aware impact scoring.

## Features

- **Terminal UI** — browse, create, edit, and triage tasks without leaving the terminal
- **Web API** — REST endpoints and WebSocket for real-time updates
- **Impact scoring** — graph-based prioritization using dependency fan-out
- **Critical path analysis** — find bottleneck tasks that block the most work
- **Stale issue detection** — surface neglected tasks for triage
- **Filter presets** — save and recall complex filter configurations
- **Dependency graph** — visualize blocking relationships (D3.js, Graphviz DOT, JSON)

## Prerequisites

- Rust toolchain (1.70+)
- [Beads CLI (`bd`)](https://github.com/anthropics/beads) installed and available on `$PATH`
- A Beads-initialized repository (run `bd init` in your project)

## Build

```bash
cargo build --release
```

This produces two binaries in `target/release/`:

| Binary | Description |
|--------|-------------|
| `ramiel` | Terminal UI |
| `ramiel-web` | Web API server |

## Usage

### TUI

```bash
# Run from a Beads-initialized repository
ramiel
```

The TUI opens a two-pane interface: a task list on the left and a detail/graph/comments/timeline view on the right. Press `?` or see [docs/keybindings.md](docs/keybindings.md) for the full keybinding reference.

**Quick start keys:**

| Key | Action |
|-----|--------|
| `j`/`k` | Navigate tasks |
| `Enter`/`Tab` | Focus detail pane |
| `n` | Create task |
| `e` | Edit task |
| `c` | Claim task |
| `x` | Close task |
| `f` | Cycle status filter |
| `/` | Search |
| `q` | Quit |

### Web Server

```bash
# Start on default port 7654
ramiel-web

# Custom port and working directory
ramiel-web --port 8080 --dir /path/to/beads-repo
```

The server provides REST endpoints at `/api/*` and a WebSocket at `/ws` for real-time updates. Static files are served from the `static/` directory. See [docs/api.md](docs/api.md) for the full API reference.

## Configuration

Filter presets are stored in `~/.config/ramiel/presets.toml`:

```toml
[[presets]]
name = "My Bugs"
status_filter = "ready"
priority_filter = "0-2"
type_filter = "bug"
my_tasks_only = true
sort_field = "impact"
sort_ascending = false
```

Quick-apply presets with number keys `1`-`9` in the TUI, or press `P` to browse them.

## Documentation

- [Architecture Overview](docs/architecture.md) — system design, module structure, and data flow
- [Keybinding Reference](docs/keybindings.md) — complete TUI keyboard shortcuts
- [Web API Reference](docs/api.md) — REST endpoints and WebSocket protocol

## License

See [LICENSE](LICENSE) for details.
