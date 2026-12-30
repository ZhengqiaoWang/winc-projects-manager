# Changelog

## 0.2.0

- Add macOS support: prebuilt archives for macOS arm64 and x64, ad-hoc signed during the release
  build, alongside the existing Windows and Linux targets.
- Add a sidebar search field that filters saved projects by alias, group, tag and location, and
  Winc's recent projects by name and location.
- Show Winc's recent projects and projects open in other windows in a read-only sidebar section;
  clicking an entry shows its detail card so the user can choose New Window or Current Window, and
  unsaved recent projects also appear in Quick Switch.
- Pin the project detail card above the scrolling project lists so its information and open buttons
  stay visible regardless of how many projects are listed.
- Make the "Winc Recent Projects" section collapsible with an arrow header, and move the
  `projects.json` editing hint and the unsaved-recent-note into hover tooltips to save vertical space.
- Handwritten remote (SSH) projects must have their folder opened in Winc once before they can be
  opened from this plugin; the `-32006` error message now explains this, and the README documents
  the prerequisite.
- Duplicate locations in `projects.json` are now reported as a parsing error with both entry
  numbers instead of silently dropping the second entry's alias, group and tags on save.
- Quick Switch discards queued shortcut triggers that have outlived Winc's 5-second one-time
  interaction window, and translates `-32004` / `-32008` from `winc/showPick` into an actionable
  retry message instead of showing the host's technical error text.

## 0.1.1

- Build Windows targets with `-C target-feature=+crt-static` through `.cargo/config.toml`, so the
  executable no longer depends on `VCRUNTIME140.dll`.
- Releases are immutable: the Native workflow refuses to overwrite an existing release and checks
  that the tag matches `v<version>`; `scripts/binaries.py` enforces the same rules and refuses to
  change binaries already recorded for a tag.

## 0.1.0

- First release: sidebar project list grouped by `group`, save the current folder as a project,
  open in a new or the current window, Quick Switch via `Ctrl+Alt+P` or the status bar, and
  buttons to edit `projects.json` and reload it.
- Interface and messages follow Winc's interface language (Simplified Chinese and English).
- Follows the Winc Registry layout under `plugins/winc-projects-manager`; prebuilt archives for
  Windows x64/arm64 and Linux x64/arm64 are built by GitHub Actions and listed in `main.binaries`
  after the first release.
