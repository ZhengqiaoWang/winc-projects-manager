#!/usr/bin/env python3
"""Cross-file consistency checks for the plugin repository.

Usage: python3 -I scripts/check.py

Complements `winc plugin check` (schema validation) by checking invariants that
span multiple files: locales, manifest, Cargo/CHANGELOG versions, icons, CI
build matrix, release target list, keybinding/action and process permissions.
"""

import hashlib
import json
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PLUGIN_DIR = ROOT / "plugins" / "winc-projects-manager"
MANIFEST = PLUGIN_DIR / "plugin.json"
CARGO = PLUGIN_DIR / "Cargo.toml"
CHANGELOG = PLUGIN_DIR / "CHANGELOG.md"
WORKFLOW = ROOT / ".github" / "workflows" / "native.yml"
BINARIES = ROOT / "scripts" / "binaries.py"

errors = []
notes = []


def check(condition, message):
    if not condition:
        errors.append(message)


def read_json(path):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except Exception as e:
        errors.append(f"{path.relative_to(ROOT)}: invalid JSON: {e}")
        return {}


def placeholders(text):
    return set(re.findall(r"%([A-Za-z0-9._-]+)%", text))


def collect_strings(value):
    if isinstance(value, str):
        yield value
    elif isinstance(value, dict):
        for item in value.values():
            yield from collect_strings(item)
    elif isinstance(value, list):
        for item in value:
            yield from collect_strings(item)


def main():
    manifest = read_json(MANIFEST)
    if not manifest:
        return 1
    version = manifest.get("version", "")
    plugin_id = manifest.get("id", "")
    check(bool(re.fullmatch(r"\d+\.\d+\.\d+", version)), f"invalid version: {version}")
    check(plugin_id.endswith(".winc-projects-manager"), f"unexpected plugin id: {plugin_id}")

    # Version consistency across manifest, Cargo.toml and CHANGELOG.md.
    cargo_text = CARGO.read_text(encoding="utf-8")
    cargo_version = re.search(r'(?m)^version\s*=\s*"([^"]+)"', cargo_text)
    check(
        cargo_version is not None and cargo_version.group(1) == version,
        f"Cargo.toml version {cargo_version.group(1) if cargo_version else None} != {version}",
    )
    changelog = CHANGELOG.read_text(encoding="utf-8")
    head = re.search(r"(?m)^##\s+(\d+\.\d+\.\d+)\s*$", changelog)
    check(
        head is not None and head.group(1) == version,
        f"CHANGELOG.md latest version {head.group(1) if head else None} != {version}",
    )

    # Locales: identical key sets, non-empty strings, all placeholders resolvable.
    locales = {}
    for name in ("en-US", "zh-CN"):
        path = PLUGIN_DIR / "locales" / f"{name}.json"
        data = read_json(path)
        locales[name] = data
        check(isinstance(data, dict) and bool(data), f"{path.name}: expected a non-empty object")
        for key, value in data.items():
            check(isinstance(value, str) and bool(value.strip()), f"{name}.json: empty value for {key}")
    check(
        set(locales["en-US"]) == set(locales["zh-CN"]),
        "locale key mismatch: "
        f"en-US only={sorted(set(locales['en-US']) - set(locales['zh-CN']))}, "
        f"zh-CN only={sorted(set(locales['zh-CN']) - set(locales['en-US']))}",
    )
    used_placeholders = set().union(
        *(placeholders(text) for text in collect_strings(manifest))
    )
    all_keys = set(locales["en-US"]) | set(locales["zh-CN"])
    check(
        used_placeholders <= all_keys,
        f"plugin.json references undefined locale keys: {sorted(used_placeholders - all_keys)}",
    )
    check(
        all_keys <= used_placeholders,
        f"unused locale keys: {sorted(all_keys - used_placeholders)}",
    )

    # Platforms, main.command, permissions and referenced files.
    platforms = manifest.get("platforms", [])
    main = manifest.get("main", {})
    check(set(platforms) == set(main.get("platforms", [])), "platforms and main.platforms differ")
    command = main.get("command", {})
    check(set(command) == set(platforms), "main.command must cover every platform")
    cmds = set(command.values())
    stems = {cmd.removesuffix(".exe") for cmd in cmds}
    check(len(stems) == 1, f"main.command entries must share one binary name: {cmds}")
    permissions = manifest.get("permissions", [])
    check("projects" in permissions, "missing projects permission for getProjects")
    process_cmds = {
        entry.get("command")
        for entry in permissions
        if isinstance(entry, dict) and entry.get("kind") == "process"
    }
    check(process_cmds == cmds, f"process permissions {process_cmds} do not match main.command {cmds}")

    files = set(main.get("files", []))
    for page in manifest.get("contributes", {}).get("pages", []):
        files.add(page.get("icon"))
    for rel in files:
        check(bool(rel) and (PLUGIN_DIR / rel).is_file(), f"missing referenced file: {rel}")
    for rel in files:
        if rel and rel.endswith(".svg"):
            try:
                ET.parse(PLUGIN_DIR / rel)
            except Exception as e:
                errors.append(f"invalid SVG {rel}: {e}")

    # Settings and keybinding consistency.
    settings = manifest.get("contributes", {}).get("settings", [])
    for setting in settings:
        check(
            setting.get("default") in setting.get("options", []),
            f"setting {setting.get('key')} default is not among its options",
        )
        labels = setting.get("optionLabels", [])
        check(
            len(labels) == len(setting.get("options", [])),
            f"setting {setting.get('key')} optionLabels count mismatch",
        )
        for label in labels:
            check(
                placeholders(label) <= all_keys,
                f"setting {setting.get('key')} has undefined label placeholder: {label}",
            )
    source_text = "\n".join(
        path.read_text(encoding="utf-8") for path in (PLUGIN_DIR / "src").glob("*.rs")
    )
    actions = set(re.findall(r'Some\("([a-z-]+)"\)\s*=>', source_text))
    for binding in manifest.get("contributes", {}).get("keybindings", []):
        prefix = f"main:{plugin_id}."
        cmd = binding.get("command", "")
        check(cmd.startswith(prefix), f"keybinding command must start with {prefix}: {cmd}")
        action = cmd[len(prefix) :]
        check(action in actions, f"keybinding action {action} has no dispatch branch in src/")

    # Release targets: CI matrix, scripts/binaries.py and main.binaries.
    binaries_py = BINARIES.read_text(encoding="utf-8")
    target_match = re.search(r"TARGETS\s*=\s*\[(.*?)\]", binaries_py, re.S)
    targets = set(re.findall(r'"([a-z]+-[a-z0-9]+)"', target_match.group(1))) if target_match else set()
    workflow_text = WORKFLOW.read_text(encoding="utf-8")
    build_match = re.search(r"build:.*?matrix:(.*?)runs-on:", workflow_text, re.S)
    ci_targets = set(re.findall(r"name:\s*([a-z]+-[a-z0-9]+)", build_match.group(1))) if build_match else set()
    check(bool(targets), "cannot parse TARGETS from scripts/binaries.py")
    check(targets == ci_targets, f"CI build matrix {ci_targets} != scripts/binaries.py {targets}")
    for target in targets:
        os_name, _ = target.split("-", 1)
        check(os_name in platforms, f"target {target} has no matching platform in plugin.json")
        check(
            'zip="dist/winc-projects-manager-$TARGET_NAME.zip"' in workflow_text,
            "CI package step does not produce winc-projects-manager-$TARGET_NAME.zip",
        )
        break
    check(
        "cargo fmt --all --check" in workflow_text
        and "cargo clippy" in workflow_text
        and "cargo test --workspace" in workflow_text,
        "CI check job is missing format/clippy/test",
    )
    check("tools/mock_winc.py" in workflow_text, "CI check job does not run the mock host smoke test")
    check("scripts/check.py" in workflow_text, "CI check job does not run scripts/check.py")

    binaries = main.get("binaries", {})
    tags = set()
    for target, entry in binaries.items():
        check(target in targets, f"main.binaries has unknown target: {target}")
        url = str(entry.get("url", ""))
        tag = re.search(r"/releases/download/([^/]+)/", url)
        if tag:
            tags.add(tag.group(1))
        sha = str(entry.get("sha256", ""))
        check(bool(re.fullmatch(r"[0-9a-f]{64}", sha)), f"main.binaries.{target}: bad sha256")
        check(isinstance(entry.get("size"), int) and entry["size"] > 0, f"main.binaries.{target}: bad size")
    if binaries:
        check(len(tags) == 1, f"main.binaries mixes release tags: {sorted(tags)}")
        if tags == {f"v{version}"}:
            check(
                set(binaries) == targets,
                f"main.binaries for v{version} is missing targets: {sorted(targets - set(binaries))}",
            )
        else:
            notes.append(f"main.binaries still points to {sorted(tags)}; needs release v{version} and backfill")

    # Local dev binary digest, when present.
    dev_bin = PLUGIN_DIR / ".winc-bin"
    digest_file = dev_bin / ".sha256"
    if digest_file.is_file():
        exe = dev_bin / ("winc-projects-manager.exe" if sys.platform == "win32" else "winc-projects-manager")
        if exe.is_file():
            actual = hashlib.sha256(exe.read_bytes()).hexdigest()
            check(digest_file.read_text(encoding="utf-8").strip() == actual, ".winc-bin/.sha256 mismatch")

    # README language separation and existence of linked docs.
    en_readme = (PLUGIN_DIR / "README.md").read_text(encoding="utf-8")
    zh_readme = (PLUGIN_DIR / "README.zh-CN.md").read_text(encoding="utf-8")
    check(not re.search(r"[\u3400-\u9fff]", en_readme), "English README contains Chinese characters")
    check(bool(re.search(r"[\u3400-\u9fff]", zh_readme)), "Chinese README has no Chinese characters")
    check((ROOT / "README.md").is_file() and (ROOT / "README.zh-CN.md").is_file(), "root READMEs are missing")
    for name in ("README.md", "README.zh-CN.md"):
        check((PLUGIN_DIR / name).is_file(), f"missing plugin {name}")

    for note in notes:
        print(f"note: {note}")
    for error in errors:
        print(f"error: {error}", file=sys.stderr)
    if errors:
        print(f"check failed: {len(errors)} error(s)", file=sys.stderr)
        return 1
    print("check passed: manifest, locales, versions, icons, CI and release targets are consistent")
    return 0


if __name__ == "__main__":
    sys.exit(main())
