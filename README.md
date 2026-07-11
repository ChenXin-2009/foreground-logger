# Foreground Logger

A Windows system tray application that silently monitors which window is in the foreground and logs the activity to a local SQLite database. Comes with a built-in GUI viewer for analyzing your computer usage.

## Features

- **Silent background logging** — runs in the system tray, polls every second
- **Activity detection** — records whether you're actively using keyboard/mouse (idle threshold: 1.5s)
- **System tray indicator** — green dot = active, red dot = idle
- **Auto-start** — install script adds a registry `Run` key
- **Local SQLite storage** — no network, no telemetry
- **GUI log viewer** — interactive timeline with zoom/drag, pie chart with program icons, filterable data table
- **Program icons** — extracts and displays native Windows icons for each application in the pie chart legend
- **Sweep-to-pie linking** — hover a timeline segment highlights its pie entry and draws a connector line
- **Color-coded timeline** — active segments use each program's pie color; idle segments show diagonal hatching
- **Time ruler** — zoomable time scale below the timeline with adaptive tick labels
- **Calendar date picker** — custom popup for quick date switching
- **i18n** — Chinese / English UI language toggle

## Binaries

| Binary | Source | Purpose |
|---|---|---|
| `foreground-logger.exe` | `src/main.rs` | Background tray logger |
| `log-viewer.exe` | `src/bin/log-viewer.rs` | GUI activity viewer |

## Installation

### Option 1: Download release zip (recommended)

Download `foreground-logger-v1.1.0.zip` from the [Releases page](https://github.com/ChenXin-2009/foreground-logger/releases), extract it, and double-click `install.bat`.

### Option 2: Install script (build from source)

Double-click `install.bat` from the repo root. It will:

1. Install Rust if missing (via `rustup-init.exe`)
2. Build both binaries with `cargo build --release`
3. Copy `foreground-logger.exe` to `%LOCALAPPDATA%\foreground-logger\`
4. Add auto-start registry key
5. Launch the logger immediately

### Option 2: Manual build

```powershell
cargo build --release
copy target\release\foreground-logger.exe %LOCALAPPDATA%\foreground-logger\
start %LOCALAPPDATA%\foreground-logger\foreground-logger.exe
```

## Usage

- **Logger** — runs automatically after install. Right-click the tray icon → **Exit** to quit.
- **Viewer** — run `log-viewer.exe` to open the activity dashboard:
  - **Sweep chart** at top: colored segments show active/idle per program; drag to pan, scroll to zoom; hover to see details
  - **Time ruler** below the sweep: adaptive tick marks (3h / 1h / 15min)
  - **Pie chart** in the right panel: program usage distribution with native icons
  - **Connector line**: hover a sweep segment → a polyline points to the corresponding pie entry
  - **Data table** below: searchable, filterable by app name; each row shows timestamp, process, and active state
  - **Calendar popup**: click the date to open a month navigator with "Today" button
  - **Language toggle**: switch between Chinese and English

## Data

- **Location**: `%LOCALAPPDATA%\foreground-logger\activity.db`
- **Schema**:

```sql
CREATE TABLE activity(
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp INTEGER NOT NULL,        -- Unix epoch seconds (UTC)
    process_name TEXT NOT NULL DEFAULT '',
    window_title TEXT NOT NULL DEFAULT '',
    mouse_active INTEGER NOT NULL DEFAULT 0  -- 1 = active, 0 = idle
);
```

## Uninstall

Run `uninstall.bat` to kill the process, remove the registry key, and optionally delete the data directory.

## Requirements

- **Windows** (uses Win32 API — Vista / 7 / 8 / 10 / 11)
- **Rust** (automatically installed by `install.bat` if missing)

## Build

```powershell
cargo build --release
```

## License

MIT
