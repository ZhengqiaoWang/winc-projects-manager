# Projects Manager

English · [Chinese](README.zh-CN.md)

A project manager for [Winc](https://winc.si): keep a list of local and SSH folders, browse them by
group and tag in the sidebar, and open them in a new window or in the current window.

The list lives in a plain JSON file, so renaming, grouping, tagging and removing projects is done by
editing that file directly. The sidebar offers a button that opens it in the Winc editor.

The sidebar, dialogs, status bar item and notifications follow Winc's interface language: Chinese
when Winc is in Chinese, English otherwise.

## Requirements

- Winc 0.4.1 or newer with v1 plugin support (community code plugins appear in the marketplace
  starting with 0.4.1).
- A prebuilt program for your platform (Windows, Linux or macOS, x64/arm64), which Winc downloads
  from this repository's GitHub Release when it installs the plugin. The Windows builds link the C
  runtime statically, so they do not need `VCRUNTIME140.dll` or the Visual C++ Redistributable.
- No other programs are required. Building from source needs Rust; see the
  [repository README](https://github.com/ZhengqiaoWang/winc-projects-manager#readme).

## Features

- **Projects sidebar**: projects are grouped by `group`; each row shows the alias, the SSH host,
  and its tags. The project matching the folder open in the window is marked with `•`.
- **Search**: the search field at the top of the sidebar filters saved projects by alias, group,
  tag and location, and recent projects by name and location.
- **Recent projects in Winc**: a read-only section lists Winc's recent projects and projects open
  in other windows, marking whether each one is already saved. Click an entry to show its detail
  card and choose how to open it, just like a saved project; unsaved recent projects also appear in
  Quick Switch.
- **Save the current folder**: when the window shows a folder that is not in the list yet, the
  sidebar offers **+ Save Current Folder as Project**. A dialog asks for an alias, pre-filled with
  the last path segment.
- **Open**: select a saved or recent project to see its detail card, pinned above the scrolling
  project lists, with **Open in New Window** and **Open in Current Window**. Both reuse Winc's own
  folder opening flow.
- **Quick Switch**: press `Ctrl+Alt+P` or click the project name in the status bar to pick a project
  from a searchable list. The open mode is controlled by the *Open mode of Quick Switch* setting
  (`newWindow` by default, or `currentWindow`).
- **Edit `projects.json` / Refresh**: the **Edit projects.json** button opens the data file in a
  text buffer; the **Refresh** button reloads it after you save your changes.
- **Tolerant parsing**: missing aliases, comma-separated tags, unknown fields (kept on write) and a
  few shorthand forms are all accepted, so the file is easy to edit by hand. Invalid JSON, invalid
  entries or duplicate locations are listed in the sidebar with the entry number, and nothing is
  overwritten until the file is fixed.

## Remote projects

A remote (SSH) project added by hand in `projects.json` can only be opened after that folder has
been opened in Winc at least once, so Winc has an existing connection to that SSH host. Until then
`winc/openFolder` refuses the request and the plugin reports that the SSH host is unavailable or
not connected yet, with a hint to open the remote folder in Winc first. Open it once through Winc's
own folder-opening flow, then use the projects sidebar or Quick Switch to reopen it.

## Data file

| System  | Path                                                                |
| ------- | ------------------------------------------------------------------- |
| Windows | `%APPDATA%\winc-projects-manager\projects.json`                     |
| Linux   | `$XDG_CONFIG_HOME/winc-projects-manager/projects.json` (or `~/.config/...`) |
| macOS   | `$XDG_CONFIG_HOME/winc-projects-manager/projects.json` (or `~/.config/...`) |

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
- A top-level array of projects is also accepted. Each location must appear at most once: duplicate
  locations are reported as an error with both entry numbers, and the file is not overwritten until
  you merge or delete the duplicate manually. This protects the alias, group and tags of the second
  entry from being silently dropped on save. Local paths are compared after normalizing slashes
  and, on Windows, case.

When the plugin saves a project it writes `projects.json.tmp`, copies the old file to
`projects.json.bak`, and then replaces `projects.json`.

## Data the program handles

- **Read from Winc**: the current folder location (local path or SSH host and path), the interface
  language, plugin settings, the recent project list and which windows have projects open
  (`winc/getProjects` and `winc/projectsChanged`), and sidebar, click, input and picker events sent
  over the plugin protocol.
- **Stored on this computer**: only `projects.json` and its `.tmp` and `.bak` companions in the
  directory listed above, or the file named by `WINC_PROJECTS_DATA`. The plugin writes this file
  when you save the current folder, and you can edit it directly.
- **Sent to other services**: nothing. The plugin makes no network requests, collects no telemetry
  and sends no data to the author or any other service. When you open a project, it asks Winc to
  open that folder; Winc handles local folders and SSH connections with the hosts you configured
  there.

## Language

The plugin ships Simplified Chinese and English. Winc picks the plugin name, page title and setting
labels from `locales/zh-CN.json` and `locales/en-US.json`; the sidebar, dialogs, status bar item and
notifications read the `locale` sent with `winc/initialize`, so they match Winc's interface language.
Changing the language of a running Winc takes effect for the plugin after Winc reloads or restarts
it.

## Permissions

- `projects`: open folders through `winc/openFolder`, which also allows opening a project from
  another SSH host.
- `file` with scope `all`: read and write `projects.json`, and open it in the editor.
- `process` for this plugin's own bundled program only: lets Winc start the plugin process.

## Settings

- **Open mode of Quick Switch** (`defaultOpenMode`): `newWindow` (default) or `currentWindow`.
  Applies to Quick Switch only; the two buttons in the sidebar always choose explicitly.

## License

MIT. See [LICENSE](LICENSE).
