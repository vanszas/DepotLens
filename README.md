# DepotLens

**Fast, native Rust Perforce (P4) desktop inspector, Win32 parallel XXH3 folder/file diff tool, `.p4ignore` storage analyzer, and batched upload planner** — built for **Unreal Engine 5 (UE5)** and massive multi-hundred-GB game/monorepo workspaces.

---

## Key Features

- **Native Perforce (P4) GUI** — Browse depot/workspace changes, pending changelists, file history, blame/annotate, team locks, and conflicts (`p4 resolve -n`) without Electron bloat.
- **Blazing-Fast Local & Project Compare** — Parallel Win32 directory walker with XXH3 partial/full hashing to diff massive UE5 workspaces side-by-side in seconds.
- **Modular Folder & Scope Filtering** — Filter by root scope (`Engine`, project folders, etc.), status (`Modified`, `Added`, `Deleted`), or code-only files.
- **`.p4ignore` Storage Analyzer** — Preview disk usage per folder, distinguish ignored vs uploadable size, and drill down into bloated build artifacts.
- **Upload Review & Dry-Run Planner** — Detached, resizable dark Bento window with auto-batched per-folder upload phases, live server benchmark & ETA sparkline, inline diff, right-click external editor diff, and mandatory confirmation warnings before any server write.
- **Live Streaming Console & Crash-Safe Queue** — Watch every `p4` command in real time, pause/stop/retry phases, or shelve drafts before publishing live.
- **MCP AI Server (`--mcp`)** — Built-in Model Context Protocol stdio server so AI coding agents can inspect P4 status, diffs, and prepare batched submits safely.

## Why DepotLens?

| Feature | P4V | Beyond Compare | DepotLens |
|---|---|---|---|
| Native Rust / low RAM | No | Yes | **Yes** |
| Parallel XXH3 UE5 folder diff | No | Partial | **Yes** |
| `.p4ignore` ignored vs pure size | No | No | **Yes** |
| Auto-batched upload + dry-run ETA | No | No | **Yes** |
| Built-in MCP server for AI agents | No | No | **Yes** |

## Quick Start

### Requirements
- Windows (Win32 parallel walker)
- Rust toolchain (`cargo` + MSVC Build Tools)
- Perforce CLI (`p4.exe`) in `PATH`

### Build & Run
```bash
git clone https://github.com/vanszas/DepotLens.git
cd DepotLens
cargo build --release
```
Run `target/release/depotlens.exe`.

### Run Tests
```bash
cargo test
```

### MCP Server Mode
```bash
depotlens.exe --mcp
```

## Architecture

DepotLens follows a strict modular layout where every source file under `src/` is kept **under 1,000 lines**:

- `src/app/` — Application state, config persistence, compare/P4 actions, upload queue, background worker loop
- `src/compare/` — Parallel Win32 directory scanner, XXH3 hashing, inline/hunk diff engine
- `src/vcs_p4/` — Perforce CLI wrapper, depot operations, batched upload planner, upload guard, storage breakdown
- `src/ui/p4_view/` — Perforce inspector panes, live console, tabs, confirmation modals, detached Upload Review window
- `src/ui/compare_view/` — Side-by-side folder & file diff UI
- `src/ui/workspace_shell/` — Reusable Bento cards, splitters, filter pills, and storage panel
- `src/mcp.rs` — Model Context Protocol stdio server

## Security & Privacy

- **Zero plaintext passwords**: Perforce authentication pipes passwords via `stdin` to `p4 login` and relies on native Perforce session tickets.
- **No secrets committed**: `.gitignore` excludes `/target/`, `.env*`, keys, certificates, and logs.
- **Mandatory server-write guards**: Every upload/submit/shelve/publish action requires explicit user confirmation.

## License

MIT (or update with your preferred license).
