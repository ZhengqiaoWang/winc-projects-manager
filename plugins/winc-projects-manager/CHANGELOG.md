# Changelog

## Unreleased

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
