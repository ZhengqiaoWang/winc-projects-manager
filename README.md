# winc-projects-manager

English · [Chinese](README.zh-CN.md)

Source repository for the **winc-projects-manager** code plugin for [Winc](https://winc.si): keep a
list of local and SSH project folders, browse them by group and tag in the sidebar, and open them
in a new window or in the current window.

- Plugin README (English): [plugins/winc-projects-manager/README.md](plugins/winc-projects-manager/README.md)
- Plugin README (Chinese): [plugins/winc-projects-manager/README.zh-CN.md](plugins/winc-projects-manager/README.zh-CN.md)
- Design and protocol notes (Chinese): [docs/winc-project-manager-design.md](docs/winc-project-manager-design.md)

## Repository layout

The repository follows the [Winc plugin specification](https://github.com/DEEIX-AI/winc-registry/blob/main/docs/plugins/README.zh-CN.md):
one plugin directory under `plugins/`, with the manifest, READMEs, license, locales, icons, source
and Cargo manifest of the plugin in that directory.

```text
.
├── Cargo.toml / Cargo.lock        # Cargo workspace and lockfile
├── README.md / README.zh-CN.md    # Repository overview (this file)
├── LICENSE                        # Repository license (MIT)
├── .github/workflows/native.yml   # Checks, native builds and GitHub Release
├── docs/                          # Design and protocol notes
├── scripts/binaries.py            # Writes main.binaries after a release
├── tools/mock_winc.py             # Protocol smoke test against a mock host
└── plugins/
    └── winc-projects-manager/     # Registered plugin directory (source.path)
        ├── plugin.json
        ├── README.md / README.zh-CN.md
        ├── LICENSE
        ├── CHANGELOG.md
        ├── Cargo.toml
        ├── locales/
        ├── icons/
        ├── src/
        └── .winc-bin/             # Local build output for development (not committed)
```

The plugin id is `zhengqiaowang.winc-projects-manager`. The display name and repository name are
`winc-projects-manager`.

## Requirements

- [Winc](https://winc.si) 0.4.0 or newer with v1 plugin support.
- Rust stable (rustfmt and clippy) to build from source.
- Python 3 to run the optional mock-host smoke test and `scripts/binaries.py`.

The plugin itself needs no other programs.

## Build and test

Run from the repository root:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --release -p winc-projects-manager
```

The release binary is `target/release/winc-projects-manager` (Windows:
`target\release\winc-projects-manager.exe`).

`.cargo/config.toml` passes `-C target-feature=+crt-static` for both Windows MSVC targets, so the
Windows executable links the C runtime statically and does not depend on `VCRUNTIME140.dll`.

For development, copy the binary into the plugin directory and load that folder as a development
plugin in Winc:

```sh
mkdir -p plugins/winc-projects-manager/.winc-bin
cp target/release/winc-projects-manager plugins/winc-projects-manager/.winc-bin/
# Windows (PowerShell):
# Copy-Item target\release\winc-projects-manager.exe plugins\winc-projects-manager\.winc-bin\
python tools/mock_winc.py
winc plugin check plugins/winc-projects-manager
```

In Winc choose **Settings > Plugins > Add Plugin > Load Development Plugin** and pick
`plugins/winc-projects-manager`.

`winc plugin pack` includes the manifest, locales, README/CHANGELOG/LICENSE and files referenced by
the manifest, but never hidden folders, so `.winc-bin/` is not packed. Registry installs use the
prebuilt archives listed in `main.binaries` instead.

## Release

The plugin is a code plugin, so its manifest must list prebuilt ZIP archives for every supported
platform and architecture in `main.binaries`. The [Native workflow](.github/workflows/native.yml)
builds them from this source and publishes a GitHub Release.

A published version is immutable. Never replace or re-upload the archives of an existing release:
every registered checksum would break. Use a new version and a new tag for each build. The
workflow only creates a release that does not exist yet and checks that the tag equals
`v<version>` from `plugin.json`; `scripts/binaries.py` enforces the same rule and refuses to
change binaries already recorded for a tag.

1. Update `version` in `plugins/winc-projects-manager/plugin.json` and
   `plugins/winc-projects-manager/Cargo.toml`, and add the release note to `CHANGELOG.md`. Commit and
   push to `main`.
2. Tag the commit with `v<version>` and push the tag (`git tag v0.1.0 && git push origin v0.1.0`),
   or run the **Native** workflow manually with that tag as input. The workflow runs checks, builds
   `winc-projects-manager-<os>-<arch>.zip` for Windows x64/arm64 and Linux x64/arm64, and creates
   the GitHub Release with those archives.
3. With the GitHub CLI authenticated, write the archive URLs, sizes and SHA-256 digests into the
   manifest:

   ```sh
   python3 -I scripts/binaries.py v0.1.0
   git add plugins/winc-projects-manager/plugin.json
   git commit -m "Add binaries for v0.1.0"
   ```

   The script reads the release assets and rewrites only `main.binaries`; it writes nothing if any of
   the four archives is missing, if the tag does not equal `v<version>`, or if it would change
   binaries already recorded under that tag.
4. Register the plugin in [winc-registry](https://github.com/DEEIX-AI/winc-registry) by adding
   `plugins/zhengqiaowang.winc-projects-manager.toml` with `repository = "ZhengqiaoWang/winc-projects-manager"`,
   `path = "plugins/winc-projects-manager"`, the version, the latest commit SHA and author credits,
   and link the workflow run in the pull request.

## License

MIT. See [LICENSE](LICENSE) and [plugins/winc-projects-manager/LICENSE](plugins/winc-projects-manager/LICENSE).
