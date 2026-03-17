# TUI Keybinding Reference

All keybindings for the `ramiel` terminal UI. Keybindings are context-dependent based on the current mode.

## Browsing Mode (Default)

### Navigation

| Key | Action |
|-----|--------|
| `j` / `Down` | Move down in task list (or scroll detail pane when focused) |
| `k` / `Up` | Move up in task list (or scroll detail pane when focused) |
| `g` | Jump to top of list |
| `G` | Jump to bottom of list |
| `Tab` | Toggle focus between list pane (left) and detail pane (right) |

### View Modes

| Key | Action |
|-----|--------|
| `v` | Cycle view mode: Detail → Graph → Comments → Timeline |
| `C` | Toggle Comments view |

### Task Actions

| Key | Action |
|-----|--------|
| `n` | Create new task |
| `N` | Create new task with current task as parent |
| `e` | Edit selected task |
| `c` | Claim task (assign to self, set in_progress) |
| `x` | Close task (with optional reason) |
| `o` | Reopen closed task |
| `R` | Refresh task data from Beads |
| `a` | Add comment (when in Comments view) |

### Labels

| Key | Action |
|-----|--------|
| `L` | Add label to selected task |
| `Ctrl+l` | Remove label from selected task |
| `#` | Filter by label |

### Filtering

| Key | Action |
|-----|--------|
| `f` | Cycle status filter: Ready → In Progress → Blocked → All |
| `/` | Enter search mode |
| `p` | Cycle priority filter: All → P0 → P1 → P2 → P3 → P4 → P0-1 → P0-2 |
| `t` | Cycle issue type filter |
| `@` | Toggle "my tasks only" filter |
| `!` | Toggle "overdue" filter |
| `0` | Reset all filters to defaults |
| `Esc` | Clear search / reset filters (press twice to fully reset) |

### Sorting

| Key | Action |
|-----|--------|
| `s` | Cycle sort field: Priority → Impact → Created → Updated → Title → ID |
| `S` | Reverse sort order |
| `i` | Sort by Impact score (descending) |

### Presets

| Key | Action |
|-----|--------|
| `1`-`9` | Quick-apply preset 1 through 9 |
| `P` | Open preset picker |
| `W` | Save current filters as a preset |

### General

| Key | Action |
|-----|--------|
| `q` / `Q` | Quit |

## Search Mode

Activated by pressing `/` in browsing mode.

| Key | Action |
|-----|--------|
| Any character | Type search query (filters task list in real time) |
| `Backspace` | Delete last character |
| `Enter` | Confirm search and return to browsing |
| `Esc` | Cancel search and clear query |

## Create / Edit Modal

Activated by `n`, `N`, or `e` in browsing mode. A multi-field form overlay.

| Key | Action |
|-----|--------|
| `Tab` | Move to next field |
| `Shift+Tab` | Move to previous field |
| `Enter` | Submit form (or insert newline in Description field) |
| `Ctrl+Enter` | Force submit from any field |
| `Ctrl+s` | Force submit from any field |
| `Left` / `h` | Move cursor left, or cycle enum value (Type, Priority, Status) |
| `Right` / `l` | Move cursor right, or cycle enum value |
| `Home` | Move cursor to start of field |
| `End` | Move cursor to end of field |
| `Backspace` | Delete character before cursor |
| Any character | Type in current field |
| `Esc` | Cancel and close modal |

**Fields:**
- **Title** — free text
- **Type** — cycle with `Left`/`Right`: task, bug, feature, chore, epic, decision
- **Priority** — cycle with `Left`/`Right`: P0 through P4
- **Description** — multiline free text (`Enter` inserts newline)
- **Parent** — free text (issue ID)
- **Status** — (edit only) cycle: open, in_progress, blocked, deferred, closed

## Label Popup

Activated by `L` (add), `Ctrl+l` (remove), or `#` (filter).

| Key | Action |
|-----|--------|
| Any character | Type label name (filters autocomplete suggestions) |
| `Tab` | Autocomplete label name |
| `j` / `Down` | Move down in suggestion list |
| `k` / `Up` | Move up in suggestion list |
| `Enter` | Submit selected label |
| `Backspace` | Delete character in label input |
| `Esc` | Cancel |

## Confirmation Prompts

For task actions like Claim and Reopen:

| Key | Action |
|-----|--------|
| `y` | Confirm action |
| `n` / `Esc` | Cancel |

For Close task:

| Key | Action |
|-----|--------|
| `y` | Close without reason |
| `r` | Enter a close reason |
| `n` / `Esc` | Cancel |

When entering a close reason:

| Key | Action |
|-----|--------|
| `Enter` | Submit reason |
| `Backspace` | Delete character |
| `Esc` | Cancel |

## Comment Input

Activated by `a` in Comments view.

| Key | Action |
|-----|--------|
| Any character | Type comment text |
| `Enter` | Insert newline |
| `Ctrl+Enter` | Submit comment |
| `Backspace` | Delete character |
| `Esc` | Cancel |

## Preset Picker

Activated by `P`.

| Key | Action |
|-----|--------|
| `j` / `Down` | Move down |
| `k` / `Up` | Move up |
| `Enter` | Load selected preset |
| `d` | Delete selected preset |
| `Esc` | Close picker |

## Preset Save Input

Activated by `W`.

| Key | Action |
|-----|--------|
| Any character | Type preset name |
| `Enter` | Save preset |
| `Backspace` | Delete character |
| `Esc` | Cancel |

If a preset with the same name exists:

| Key | Action |
|-----|--------|
| `y` | Overwrite existing preset |
| `n` / `Esc` | Cancel |
