# Changelog — Versioning

## v0.6.0 (2026-12-30)
- **A vs B Source Column Headers**: Clear left/right source labels (`A` vs `B` in Compare, `DEPOT` vs `LOCAL` in Perforce) directly above diff columns.
- **Dedicated Settings Page**: Moved `Shortcuts` and `Changelog` out of the top bar into a new `Settings` page in the left sidebar.
- **GitHub Update Checker**: Check latest releases from GitHub inside `Settings → Updates` with version comparison and release notes.

## v0.5.0 (2026-12-30)
- **Zero-Clipping Layout**: Fixed right-edge clipping on Compare `A / B` path bar, 2-row diff header, and diff body.
- **Scope-Aware Counters**: `M / + / - / All` counts now accurately match active scope (`Project`, `Engine`, or `All`).
- **Auto Sub-Scopes**: `Source | Config | Plugins | Content` pills appear immediately in `Project` mode.
- **Customizable Shortcuts**: Live key recorder modal (`Keys` button in top bar) persisted in `config.json`.
- **Review & Next (`Space`)**: Mark current file reviewed and jump straight to the next file.
- **In-App Changelog (`Log`)**: View update history directly inside Versioning.

## v0.4.0 (2026-12-30)
- **Poppins Font**: Embedded Google Fonts `Poppins-Regular.ttf` for clean UI typography (`Consolas` kept for code).
- **DPI / Zoom Scaling**: Native `Ctrl + Scroll`, `Ctrl + +/-`, `Ctrl + 0`, and top-bar `- 100% +` control (`70%`–`160%`).
- **Quick Find (`Ctrl + F`)**: Fast keyboard-driven jump palette for Compare & Perforce files.
- **Streamlined Sidebar**: Clean 3-icon rail (`Perforce`, `Compare`, `MCP`), removed duplicate `Overview` and `Local|P4` toggle.
- **Icon-First UI**: Custom vector icons for tabs, scopes, review check, hide reviewed, edit, and diff navigation.
- **Team Locked Filter & Smart CL Summary**: One-click `Locked` filter in P4 Team tab and auto-generated CL summary on Submit.

## v0.3.0 (2026-12-29)
- **Background Auto-Sync (SWR)**: Instant cache load on open with silent background revalidation and window-focus refresh.
- **Persistent P4 Disk Cache**: Atomic JSON cache for `p4 reconcile` results.
- **Inline Code Editor**: Built-in monospace editor (`Edit` + `Ctrl+S`) with auto `p4 edit` checkout in DEV mode.
- **Project / Engine Filter**: Modular 3-way scope filter using dynamic `*.uproject` detection.

## v0.2.0 (2026-12-29)
- **Perforce RO / DEV Mode**: Read-Only safety gate in Rust + DEV toolbar (`Sync`, `Reconcile`, `Revert`, `Shelve`, `Unshelve`, `New CL`, `Resolve`, `Submit`).
- **Depot & Workspace Browsers**: Browse depot streams and local workspace files with context menus.
- **Team Visibility, History & Blame**: `p4 fstat`, `p4 filelog`, `p4 opened -a`, `p4 clients -S`, `p4 annotate`, and `.uasset`/`.umap` binary lock warnings.
- **MCP Parity**: Expanded to 14 read-only MCP tools (`--mcp`).

## v0.1.0 (2026-12-29)
- Fast parallel Win32 lockstep comparison, CRLF-insensitive diffing, `.p4ignore` support, and external editor detection with brand logos.
