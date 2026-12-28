# winc-projects-manager

English · [Chinese](README.zh-CN.md)

A project manager for [Winc](https://winc.si): keep a list of local and SSH folders, browse them by
group and tag in the sidebar, and open them in a new window or in the current window.

The list lives in a plain JSON file, so renaming, grouping, tagging and removing projects is done by
editing that file directly. The sidebar offers a button that opens it in the Winc editor.

The sidebar, dialogs, status bar item and notifications follow Winc's interface language: Chinese
when Winc is in Chinese, English otherwise.

## Features

- **Projects sidebar**: projects are grouped by `group`; each row shows the alias, the SSH host,
  and its tags. The project matching the folder open in the window is marked with `•`.
- **Save the current folder**: when the window shows a folder that is not in the list yet, the
  sidebar offers **+ Save Current Folder as Project**. A dialog asks for an alias, pre-filled with
  the last path segment.
- **Open**: select a project to see a detail card with **Open in New Window** and
  **Open in Current Window**. Both reuse Winc's own folder opening flow.
- **Quick Switch**: press `Ctrl+Alt+P` or click the project name in the status bar to pick a project
  from a searchable list. The open mode is controlled by the *Open mode of Quick Switch* setting
  (`newWindow` by default, or `currentWindow`).
- **Edit `projects.json` / Refresh**: the **Edit projects.json** button opens the data file in a
  text buffer; the **Refresh** button reloads it after you save your changes.
- **Tolerant parsing**: missing aliases, comma-separated tags, unknown fields (kept on write) and a
  few shorthand forms are all accepted, so the file is easy to edit by hand. Invalid JSON or invalid
  entries are listed in the sidebar with the entry number, and nothing is overwritten until the file
  is fixed.

## Data file

| System  | Path                                                                |
| ------- | ------------------------------------------------------------------- |
| Windows | `%APPDATA%\winc-projects-manager\projects.json`                     |
| macOS   | `~/Library/Application Support/winc-projects-manager/projects.json` |
| Linux   | `$XDG_CONFIG_HOME/winc-projects-manager/projects.json` (or `~/.config/...`) |

Set the environment variable `WINC_PROJECTS_DATA` to use another file (useful for development).

### Format

```json
{
  "version": 1,
  "projects": [
    {
      "alias": "gateway",
      "group": "Work",
      "tags": ["linux", "ssh"],
      "remote": { "host": "me@build", "path": "/home/me/gateway" }
    },
    {
      "alias": "local-project",
      "group": "Work",
      "tags": ["c++"],
      "path": "C:/work/demo"
    },
    {
      "path": "C:/work/scratch"
    }
  ]
}
```

- `path`: absolute local path (use forward slashes or escaped backslashes). Required for local
  projects.
- `remote`: SSH location, either `{ "host": "user@host", "path": "/abs/path" }` or just the host
  string `"user@host"` together with a top-level `path` that starts with `/`. `..` is not allowed.
  A project has either `path` or `remote`, not both.
- `alias`: optional; defaults to the last path segment.
- `group`: optional string; projects without one are listed in a separate ungrouped group at the
  end. Groups appear in the order they first appear in the file.
- `tags`: optional array of strings, or a comma-separated string (ASCII comma or full-width comma).
  Duplicates and surrounding spaces are removed.
- Any other field on a project or at the top level is kept when the plugin writes the file.
- A top-level array of projects is also accepted. Projects with the same location are deduplicated
  (the first one wins). Local paths are compared after normalizing slashes and, on Windows, case.

When the plugin saves a project it writes `projects.json.tmp`, copies the old file to
`projects.json.bak`, and then replaces `projects.json`.

## Permissions

- `projects`: open folders through `winc/openFolder`, which also allows opening a project from
  another SSH host.
- `file` with scope `all`: read and write `projects.json`, and open it in the editor.

## Settings

- **Open mode of Quick Switch** (`defaultOpenMode`): `newWindow` (default) or `currentWindow`.
  Applies to Quick Switch only; the two buttons in the sidebar always choose explicitly.

## Language

The plugin ships Simplified Chinese and English. Winc picks the plugin name, page title and setting
labels from `locales/zh-CN.json` and `locales/en-US.json`; the sidebar, dialogs, status bar item and
notifications read the `locale` sent with `winc/initialize`, so they match Winc's interface language.
Changing the language of a running Winc takes effect for the plugin after Winc reloads or restarts
it.

## Build

Run in the repository root (the plugin folder):

```sh
cargo test
cargo build --release
mkdir -p .winc-bin
cp target/release/winc-projects-manager .winc-bin/
# Windows (PowerShell): Copy-Item target\release\winc-projects-manager.exe .winc-bin\
```

Then in Winc: **Settings > Plugins > Add Plugin > Load Development Plugin** and pick this repository
folder.

An optional protocol smoke test (after building into `.winc-bin`) runs with
`python tools/mock_winc.py`.

`winc plugin pack` includes the manifest, locales, README/CHANGELOG/LICENSE and files referenced by
the manifest, but never hidden folders, so `.winc-bin/` is not packed. The folder works as a
development plugin as is; a distributed package needs platform binaries published through
`main.binaries`.

## License

MIT
