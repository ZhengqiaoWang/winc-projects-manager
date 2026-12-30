"""Mock Winc host to smoke-test winc-projects-manager over the plugin protocol."""

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PLUGIN = ROOT / "plugins" / "winc-projects-manager"
EXE = os.environ.get(
    "WINC_PROJECTS_EXE",
    str(
        PLUGIN
        / ".winc-bin"
        / ("winc-projects-manager.exe" if sys.platform == "win32" else "winc-projects-manager")
    ),
)

if sys.platform == "win32":
    INITIAL_WORKSPACE = "C:\\work\\demo"
    LOCAL_PATH = "C:/work/demo"
    NEW_WORKSPACE = "C:/work/new"
else:
    INITIAL_WORKSPACE = "/work/demo"
    LOCAL_PATH = "/work/demo"
    NEW_WORKSPACE = "/work/new"


class Proc:
    def __init__(self, data_path):
        env = dict(os.environ, WINC_PROJECTS_DATA=data_path)
        self.p = subprocess.Popen(
            [EXE],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            env=env,
        )

    def send(self, method, params):
        body = json.dumps({"jsonrpc": "2.0", "method": method, "params": params}).encode()
        self.raw(b"Content-Length: %d\r\n\r\n" % len(body) + body)

    def raw(self, payload):
        self.p.stdin.write(payload)
        self.p.stdin.flush()

    def reply(self, rid, result):
        body = json.dumps({"jsonrpc": "2.0", "id": rid, "result": result}).encode()
        self.p.stdin.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
        self.p.stdin.flush()

    def error(self, rid, code, message):
        body = json.dumps(
            {"jsonrpc": "2.0", "id": rid, "error": {"code": code, "message": message}}
        ).encode()
        self.p.stdin.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
        self.p.stdin.flush()

    def read(self):
        length = None
        while True:
            line = self.p.stdout.readline()
            if not line:
                return None
            line = line.strip()
            if not line:
                if length is not None:
                    break
                continue
            name, _, value = line.partition(b":")
            if name.lower() == b"content-length":
                length = int(value)
        return json.loads(self.p.stdout.read(length))

    def expect_notify(self, method, pred=None):
        msg = self.read()
        assert msg is not None, f"eof while waiting for {method}"
        assert msg.get("method") == method, f"expected {method}, got {msg}"
        if pred is not None:
            assert pred(msg.get("params", {})), f"unexpected {method} params: {msg}"
        return msg.get("params", {})

    def expect_request(self, method):
        msg = self.read()
        assert msg is not None, f"eof while waiting for request {method}"
        assert msg.get("method") == method, f"expected request {method}, got {msg}"
        assert "id" in msg, f"expected request id: {msg}"
        return msg["id"], msg.get("params", {})


def until_render(proc):
    """Read messages until the next page render; return (nodes, other notifications)."""
    seen = []
    while True:
        msg = proc.read()
        assert msg is not None, f"eof before render; seen={seen}"
        assert "id" not in msg, f"unexpected host request: {msg}"
        if msg.get("method") == "winc/render":
            assert msg["params"].get("page") == "projects"
            return msg["params"]["nodes"], seen
        seen.append(msg)


def notes_by_method(seen, method):
    return [m.get("params", {}) for m in seen if m.get("method") == method]


def find(node_id, nodes):
    for node in nodes:
        if node.get("id") == node_id:
            return node
        for key in ("children", "items"):
            found = find(node_id, node.get(key, []))
            if found is not None:
                return found
    return None


def main():
    tmp = tempfile.mkdtemp(prefix="wpm-mock-")
    data = os.path.join(tmp, "projects.json")
    proc = Proc(data)

    # 1. initialize with a folder that is not saved yet
    proc.send(
        "winc/initialize",
        {
            "protocol": 1,
            "version": "0.4.0",
            "capabilities": {},
            "plugin": "zhengqiaowang.winc-projects-manager",
            "locale": "zh-CN",
            "settings": {"defaultOpenMode": "newWindow"},
            "workspace": {"path": INITIAL_WORKSPACE, "remote": None},
            "folders": [],
            "window": 1,
        },
    )
    status = proc.expect_notify("winc/setStatus")
    assert status == {"id": "current", "text": None}, status
    rid, params = proc.expect_request("winc/getProjects")
    assert params == {"watch": True}, params
    proc.reply(rid, {"projects": []})

    # 2. page opened -> header offers save button
    proc.send("winc/pageOpened", {"page": "projects", "tab": 2})
    nodes = proc.expect_notify("winc/render", lambda p: p.get("page") == "projects")["nodes"]
    assert find("save_current", nodes) is not None, "save button missing"
    assert find("tree.main", nodes) is None

    # 3. click save -> showInput -> save -> render tree + status
    proc.send("winc/click", {"page": "projects", "tab": 2, "id": "save_current"})
    rid, params = proc.expect_request("winc/showInput")
    assert params["value"] == "demo", params
    proc.reply(rid, {"value": "我的项目"})
    nodes, seen = until_render(proc)
    infos = notes_by_method(seen, "winc/notify")
    assert any("已保存项目" in n["message"] for n in infos), infos
    statuses = notes_by_method(seen, "winc/setStatus")
    assert statuses and statuses[-1]["text"] == "项目：我的项目", statuses
    tree = find("tree.main", nodes)
    assert tree is not None
    proj = tree["items"][0]["items"][0]
    assert proj["text"] == "• 我的项目", proj
    assert find("detail", nodes) is not None
    with open(data, encoding="utf-8") as fh:
        saved = json.load(fh)
    assert saved["projects"][0]["alias"] == "我的项目"
    assert saved["projects"][0]["path"] == INITIAL_WORKSPACE

    # 4. click tree item -> change, then open in new window
    pid = proj["id"]
    proc.send("winc/click", {"page": "projects", "tab": 2, "id": "tree.main", "item": pid})
    until_render(proc)
    proc.send("winc/change", {"page": "projects", "id": "tree.main", "property": "selected", "value": pid})
    until_render(proc)
    proc.send("winc/click", {"page": "projects", "tab": 2, "id": "open_new"})
    rid, params = proc.expect_request("winc/openFolder")
    assert params == {"path": INITIAL_WORKSPACE, "newWindow": True}, params
    proc.reply(rid, {})

    # 5. quick switch via action -> showPick -> openFolder (respect setting currentWindow)
    proc.send("winc/settingsChanged", {"settings": {"defaultOpenMode": "currentWindow"}})
    proc.send("winc/action", {"action": "quick-switch"})
    rid, params = proc.expect_request("winc/showPick")
    assert len(params["items"]) == 1 and params["items"][0]["label"] == "• 我的项目", params
    proc.reply(rid, {"index": 0})
    rid, params = proc.expect_request("winc/openFolder")
    assert params == {"path": INITIAL_WORKSPACE, "newWindow": False}, params
    proc.reply(rid, {})

    # 6. status bar click -> quick switch -> cancel
    proc.send("winc/statusClicked", {"id": "current"})
    rid, _ = proc.expect_request("winc/showPick")
    proc.reply(rid, {"index": None})

    # 7. edit data file (opens in editor as text)
    proc.send("winc/click", {"page": "projects", "tab": 2, "id": "edit_data"})
    _, seen = until_render(proc)
    opened = notes_by_method(seen, "winc/openFile")
    assert opened and opened[0].get("path") == data and opened[0].get("view") == "text", seen

    # 8. corrupt file + reload -> error state, file untouched, save refused
    with open(data, "w", encoding="utf-8") as fh:
        fh.write("{ broken")
    proc.send("winc/click", {"page": "projects", "tab": 2, "id": "reload"})
    nodes, seen = until_render(proc)
    assert find("tree.main", nodes) is None
    text = json.dumps(nodes, ensure_ascii=False)
    assert "projects.json 解析失败" in text, text
    assert notes_by_method(seen, "winc/setStatus")[-1]["text"] is None
    # 刷新后的错误提示在重绘之后发出。
    failure = proc.expect_notify("winc/notify")
    assert failure.get("level") == "error" and "解析失败" in failure["message"], failure
    proc.send("winc/click", {"page": "projects", "tab": 2, "id": "save_current"})
    _, seen = until_render(proc)
    errors = [n for n in notes_by_method(seen, "winc/notify") if n.get("level") == "error"]
    assert errors and "无法保存" in errors[0]["message"], seen
    with open(data, encoding="utf-8") as fh:
        assert fh.read() == "{ broken"

    # 9. fix file manually, reload -> tree restored
    with open(data, "w", encoding="utf-8") as fh:
        json.dump(
            {
                "version": 1,
                "projects": [
                    {"alias": "远端", "group": "工作", "tags": "ssh, linux", "remote": {"host": "me@build", "path": "/srv/app"}},
                    {"alias": "本地", "path": LOCAL_PATH},
                ],
            },
            fh,
            ensure_ascii=False,
        )
    proc.send("winc/click", {"page": "projects", "tab": 2, "id": "reload"})
    nodes, seen = until_render(proc)
    tree = find("tree.main", nodes)
    assert tree is not None
    assert tree["items"][0]["text"] == "工作", tree["items"][0]
    assert tree["items"][0]["items"][0]["icon"] == "icons/project-remote.svg"
    assert tree["items"][1]["text"] == "未分组"
    assert tree["items"][1]["items"][0]["text"] == "• 本地"
    note = proc.expect_notify("winc/notify")
    assert note["message"] == "已重新加载 projects.json", note

    # 10. remote open request, host error mapped to a readable message
    remote_id = tree["items"][0]["items"][0]["id"]
    proc.send("winc/change", {"page": "projects", "id": "tree.main", "property": "selected", "value": remote_id})
    until_render(proc)
    proc.send("winc/click", {"page": "projects", "tab": 2, "id": "open_current"})
    rid, params = proc.expect_request("winc/openFolder")
    assert params == {"remote": {"host": "me@build", "path": "/srv/app"}, "newWindow": False}, params
    proc.error(rid, -32006, "host unavailable")
    _, seen = until_render(proc)
    errors = [n for n in notes_by_method(seen, "winc/notify") if n.get("level") == "error"]
    assert errors and "SSH" in errors[0]["message"], seen

    # 11. workspaceChanged to remote folder marks the current project
    proc.send("winc/workspaceChanged", {"path": None, "remote": {"host": "me@build", "path": "/srv/app"}})
    nodes, seen = until_render(proc)
    statuses = notes_by_method(seen, "winc/setStatus")
    assert statuses and statuses[-1]["text"] == "项目：远端", statuses
    tree = find("tree.main", nodes)
    assert tree["items"][0]["items"][0]["text"] == "• 远端"

    # 12. exit
    proc.send("winc/exit", {})
    proc.p.wait(timeout=5)
    err = proc.p.stderr.read().decode(errors="replace")
    assert err.strip() == "", err

    # 13. English UI: everything follows the locale sent with winc/initialize
    en = Proc(data)
    en.send(
        "winc/initialize",
        {
            "protocol": 1,
            "version": "0.4.0",
            "capabilities": {},
            "plugin": "zhengqiaowang.winc-projects-manager",
            "locale": "en-US",
            "settings": {"defaultOpenMode": "newWindow"},
            "workspace": {"path": LOCAL_PATH, "remote": None},
            "folders": [],
            "window": 1,
        },
    )
    status = en.expect_notify("winc/setStatus")
    assert status["text"] == "Project: 本地", status
    rid, params = en.expect_request("winc/getProjects")
    assert params == {"watch": True}, params
    en.reply(rid, {"projects": []})
    en.send("winc/pageOpened", {"page": "projects", "tab": 2})
    nodes = en.expect_notify("winc/render", lambda p: p.get("page") == "projects")["nodes"]
    text = json.dumps(nodes, ensure_ascii=False)
    assert "Current: 本地" in text, text
    assert "Edit projects.json" in text and "Refresh" in text, text
    tree = find("tree.main", nodes)
    assert tree["items"][1]["text"] == "Ungrouped", tree["items"][1]
    assert "未分组" not in text, text

    local_id = tree["items"][1]["items"][0]["id"]
    en.send("winc/change", {"page": "projects", "id": "tree.main", "property": "selected", "value": local_id})
    nodes, _ = until_render(en)
    detail = json.dumps(find("detail", nodes), ensure_ascii=False)
    assert f"Location: {LOCAL_PATH}" in detail, detail
    assert "Group: Ungrouped · Tags: None" in detail, detail
    assert "Open in New Window" in detail and "Open in Current Window" in detail, detail

    en.send("winc/action", {"action": "quick-switch"})
    rid, params = en.expect_request("winc/showPick")
    assert params["title"] == "Open Project", params
    assert params["placeholder"] == "Filter by name, group, tag or path", params
    assert params["items"][0]["label"] == "远端", params
    assert params["items"][0]["detail"] == "工作 · ssh, linux · me@build:/srv/app", params
    assert params["items"][1]["label"] == "• 本地", params
    assert params["items"][1]["detail"] == f"Ungrouped · {LOCAL_PATH}", params
    en.reply(rid, {"index": None})

    en.send("winc/workspaceChanged", {"path": NEW_WORKSPACE, "remote": None})
    nodes, seen = until_render(en)
    assert notes_by_method(seen, "winc/setStatus")[-1]["text"] is None
    assert find("save_current", nodes) is not None
    en.send("winc/click", {"page": "projects", "tab": 2, "id": "save_current"})
    rid, params = en.expect_request("winc/showInput")
    assert params["title"] == "Save Current Folder as Project", params
    assert params["placeholder"] == "Project alias", params
    assert params["value"] == "new", params
    en.reply(rid, {"value": "English Project"})
    nodes, seen = until_render(en)
    infos = [n["message"] for n in notes_by_method(seen, "winc/notify")]
    assert "Saved project: English Project" in infos, infos
    assert notes_by_method(seen, "winc/setStatus")[-1]["text"] == "Project: English Project"
    tree = find("tree.main", nodes)
    assert tree["items"][-1]["items"][-1]["text"] == "• English Project", tree

    en.send("winc/click", {"page": "projects", "tab": 2, "id": "reload"})
    nodes, seen = until_render(en)
    note = en.expect_notify("winc/notify")
    assert note["message"] == "Reloaded projects.json", note
    en.send("winc/exit", {})
    en.p.wait(timeout=5)
    assert en.p.stderr.read().decode(errors="replace").strip() == ""

    # 14. English error state with an invalid data file
    bad_data = os.path.join(tmp, "broken", "projects.json")
    os.makedirs(os.path.dirname(bad_data))
    with open(bad_data, "w", encoding="utf-8") as fh:
        fh.write("{ broken")
    broken = Proc(bad_data)
    broken.send(
        "winc/initialize",
        {
            "protocol": 1,
            "version": "0.4.0",
            "capabilities": {},
            "plugin": "zhengqiaowang.winc-projects-manager",
            "locale": "en-US",
            "settings": {},
            "workspace": None,
            "folders": [],
            "window": 1,
        },
    )
    assert broken.expect_notify("winc/setStatus")["text"] is None
    rid, params = broken.expect_request("winc/getProjects")
    assert params == {"watch": True}, params
    broken.reply(rid, {"projects": []})
    broken.send("winc/pageOpened", {"page": "projects", "tab": 2})
    nodes = broken.expect_notify("winc/render", lambda p: p.get("page") == "projects")["nodes"]
    text = json.dumps(nodes, ensure_ascii=False)
    assert "Failed to parse projects.json" in text, text
    assert "JSON syntax error" in text, text
    assert "解析失败" not in text, text
    broken.send("winc/exit", {})
    broken.p.wait(timeout=5)
    assert broken.p.stderr.read().decode(errors="replace").strip() == ""

    # 15. recent projects + sidebar filter (zh-CN)
    recent_data = os.path.join(tmp, "recent", "projects.json")
    os.makedirs(os.path.dirname(recent_data))
    with open(recent_data, "w", encoding="utf-8") as fh:
        json.dump({"version": 1, "projects": [{"alias": "本地", "path": LOCAL_PATH}]}, fh)
    zh = Proc(recent_data)
    zh.send(
        "winc/initialize",
        {
            "protocol": 1,
            "version": "0.4.0",
            "capabilities": {},
            "plugin": "zhengqiaowang.winc-projects-manager",
            "locale": "zh-CN",
            "settings": {"defaultOpenMode": "newWindow"},
            "workspace": None,
            "folders": [],
            "window": 1,
        },
    )
    assert zh.expect_notify("winc/setStatus")["text"] is None
    rid, params = zh.expect_request("winc/getProjects")
    assert params == {"watch": True}, params
    initial_recent = [
        {"path": LOCAL_PATH, "remote": None, "name": "本地", "pinned": True, "openedAt": 1000, "window": 2},
        {"path": NEW_WORKSPACE, "remote": None, "name": "未保存目录", "pinned": False, "openedAt": 2000, "window": None},
    ]
    zh.reply(rid, {"projects": initial_recent})
    zh.send("winc/pageOpened", {"page": "projects", "tab": 2})
    nodes = zh.expect_notify("winc/render", lambda p: p.get("page") == "projects")["nodes"]
    filt = find("filter", nodes)
    assert filt is not None and filt["value"] == "", filt
    assert "搜索项目" in filt["placeholder"], filt
    saved_tree = find("tree.main", nodes)
    assert saved_tree is not None and len(saved_tree["items"][0]["items"]) == 1, saved_tree
    recent_tree = find("tree.recent", nodes)
    assert recent_tree is not None and len(recent_tree["items"]) == 2, recent_tree
    assert "已保存" in recent_tree["items"][0]["detail"], recent_tree
    assert "未保存" in recent_tree["items"][1]["detail"], recent_tree
    assert "其他窗口打开中" in recent_tree["items"][0]["detail"], recent_tree

    zh.send("winc/input", {"page": "projects", "id": "filter", "value": "未保存"})
    nodes, _ = until_render(zh)
    assert find("filter", nodes)["value"] == "未保存", find("filter", nodes)
    assert find("tree.main", nodes) is None
    assert "没有匹配的项目" in json.dumps(nodes, ensure_ascii=False)
    assert len(find("tree.recent", nodes)["items"]) == 1

    zh.send("winc/input", {"page": "projects", "id": "filter", "value": ""})
    nodes, _ = until_render(zh)
    assert find("tree.main", nodes) is not None
    assert len(find("tree.recent", nodes)["items"]) == 2

    zh.send("winc/projectsChanged", {"projects": [initial_recent[1]]})
    nodes, _ = until_render(zh)
    assert len(find("tree.recent", nodes)["items"]) == 1, find("tree.recent", nodes)

    assert find("lists", nodes)["grow"] is True, find("lists", nodes)

    recent_id = find("tree.recent", nodes)["items"][0]["id"]
    zh.send("winc/click", {"page": "projects", "tab": 2, "id": "tree.recent", "item": recent_id})
    nodes, _ = until_render(zh)
    ids = [node.get("id") for node in nodes]
    assert ids.index("detail") < ids.index("lists"), ids
    assert find("tree.recent", nodes)["selected"] == recent_id, find("tree.recent", nodes)
    assert find("tree.main", nodes)["selected"] is None, find("tree.main", nodes)
    detail = json.dumps(find("detail", nodes), ensure_ascii=False)
    assert "未保存目录" in detail and "状态：未保存" in detail, detail
    assert "不会自动写入 projects.json" not in detail, detail
    recent_item = next(
        item for item in find("tree.recent", nodes)["items"] if item["id"] == recent_id
    )
    assert "不会自动写入 projects.json" in recent_item["tooltip"], recent_item
    assert "别名、分组和标签可在 projects.json 中直接修改" in find("edit_data", nodes)["tooltip"]
    assert '"id": "open_new"' in detail and '"id": "open_current"' in detail, detail
    zh.send("winc/click", {"page": "projects", "tab": 2, "id": "open_new"})
    rid, params = zh.expect_request("winc/openFolder")
    assert params == {"path": NEW_WORKSPACE, "newWindow": True}, params
    zh.reply(rid, {})
    zh.send("winc/click", {"page": "projects", "tab": 2, "id": "open_current"})
    rid, params = zh.expect_request("winc/openFolder")
    assert params == {"path": NEW_WORKSPACE, "newWindow": False}, params
    zh.reply(rid, {})

    assert find("toggle_recent", nodes)["text"].startswith("▾"), find("toggle_recent", nodes)
    zh.send("winc/click", {"page": "projects", "tab": 2, "id": "toggle_recent"})
    nodes, _ = until_render(zh)
    assert find("tree.recent", nodes) is None, nodes
    assert find("toggle_recent", nodes)["text"].startswith("▸"), find("toggle_recent", nodes)
    zh.send("winc/click", {"page": "projects", "tab": 2, "id": "toggle_recent"})
    nodes, _ = until_render(zh)
    assert find("tree.recent", nodes) is not None, nodes

    zh.send("winc/action", {"action": "quick-switch"})
    rid, params = zh.expect_request("winc/showPick")
    assert [item["label"] for item in params["items"]] == ["本地", "未保存目录"], params
    assert params["items"][1]["detail"].startswith("Winc 最近项目"), params
    zh.reply(rid, {"index": None})
    zh.send("winc/exit", {})
    zh.p.wait(timeout=5)
    assert zh.p.stderr.read().decode(errors="replace").strip() == ""

    # 16. recent projects + filter labels in English
    en_recent = Proc(recent_data)
    en_recent.send(
        "winc/initialize",
        {
            "protocol": 1,
            "version": "0.4.0",
            "capabilities": {},
            "plugin": "zhengqiaowang.winc-projects-manager",
            "locale": "en-US",
            "settings": {},
            "workspace": None,
            "folders": [],
            "window": 1,
        },
    )
    assert en_recent.expect_notify("winc/setStatus")["text"] is None
    rid, params = en_recent.expect_request("winc/getProjects")
    assert params == {"watch": True}, params
    en_recent.reply(rid, {"projects": [initial_recent[1]]})
    en_recent.send("winc/pageOpened", {"page": "projects", "tab": 2})
    nodes = en_recent.expect_notify("winc/render", lambda p: p.get("page") == "projects")["nodes"]
    text = json.dumps(nodes, ensure_ascii=False)
    assert "Filter projects (alias, group, tag, path)" in text, text
    assert "Recent in Winc" in text and "click to open" not in text, text
    assert "Not saved" in text, text
    assert "未保存" not in text.replace("未保存目录", ""), text
    en_recent.send("winc/exit", {})
    en_recent.p.wait(timeout=5)
    assert en_recent.p.stderr.read().decode(errors="replace").strip() == ""

    # 17. save dialog outcomes: cancel, blank alias, duplicate, race, RPC error, write failure
    edge_data = os.path.join(tmp, "edge", "projects.json")
    os.makedirs(os.path.dirname(edge_data))
    edge = Proc(edge_data)
    edge.send(
        "winc/initialize",
        {
            "protocol": 1,
            "version": "0.4.0",
            "capabilities": {},
            "plugin": "zhengqiaowang.winc-projects-manager",
            "locale": "zh-CN",
            "settings": {},
            "workspace": {"path": INITIAL_WORKSPACE, "remote": None},
            "folders": [],
            "window": 1,
        },
    )
    assert edge.expect_notify("winc/setStatus")["text"] is None
    rid, _ = edge.expect_request("winc/getProjects")
    edge.reply(rid, {"projects": []})
    edge.send("winc/pageOpened", {"page": "projects", "tab": 2})
    edge.expect_notify("winc/render", lambda p: p.get("page") == "projects")

    edge.send("winc/click", {"page": "projects", "tab": 2, "id": "save_current"})
    rid, params = edge.expect_request("winc/showInput")
    assert params["value"] == "demo", params
    edge.reply(rid, {"value": None})
    assert not os.path.exists(edge_data)

    edge.send("winc/click", {"page": "projects", "tab": 2, "id": "save_current"})
    rid, _ = edge.expect_request("winc/showInput")
    edge.reply(rid, {"value": "   "})
    _, seen = until_render(edge)
    assert notes_by_method(seen, "winc/setStatus")[-1]["text"] == "项目：demo", seen
    with open(edge_data, encoding="utf-8") as fh:
        assert json.load(fh)["projects"][0]["alias"] == "demo"

    # Already saved: no showInput request is allowed before the render.
    edge.send("winc/click", {"page": "projects", "tab": 2, "id": "save_current"})
    _, seen = until_render(edge)
    assert any("项目已存在：demo" in n["message"] for n in notes_by_method(seen, "winc/notify")), seen

    # Race: switch to an unsaved folder, then another window saves it while showInput is open.
    edge.send("winc/workspaceChanged", {"path": NEW_WORKSPACE, "remote": None})
    until_render(edge)
    edge.send("winc/click", {"page": "projects", "tab": 2, "id": "save_current"})
    rid, params = edge.expect_request("winc/showInput")
    assert params["value"] == "new", params
    with open(edge_data, "w", encoding="utf-8") as fh:
        json.dump(
            {
                "version": 1,
                "projects": [
                    {"alias": "demo", "path": INITIAL_WORKSPACE},
                    {"alias": "外部项目", "path": NEW_WORKSPACE},
                ],
            },
            fh,
        )
    edge.reply(rid, {"value": "竞态别名"})
    _, seen = until_render(edge)
    assert any("项目已存在：外部项目" in n["message"] for n in notes_by_method(seen, "winc/notify")), seen
    with open(edge_data, encoding="utf-8") as fh:
        assert json.load(fh)["projects"][1]["alias"] == "外部项目"

    third = "C:/work/third" if sys.platform == "win32" else "/work/third"
    edge.send("winc/workspaceChanged", {"path": third, "remote": None})
    until_render(edge)
    edge.send("winc/click", {"page": "projects", "tab": 2, "id": "save_current"})
    rid, _ = edge.expect_request("winc/showInput")
    edge.error(rid, -32004, "timeout")
    _, seen = until_render(edge)
    assert any("无法输入项目别名" in n["message"] for n in notes_by_method(seen, "winc/notify") if n["level"] == "error"), seen

    # Write failure rolls back in-memory state and reports an error.
    os.makedirs(edge_data + ".tmp", exist_ok=True)
    edge.send("winc/click", {"page": "projects", "tab": 2, "id": "save_current"})
    rid, _ = edge.expect_request("winc/showInput")
    edge.reply(rid, {"value": "写不进去"})
    _, seen = until_render(edge)
    assert any("保存失败" in n["message"] for n in notes_by_method(seen, "winc/notify") if n["level"] == "error"), seen

    # A fresh quick-switch trigger queued behind an active dialog is still honoured.
    edge.send("winc/click", {"page": "projects", "tab": 2, "id": "save_current"})
    rid, _ = edge.expect_request("winc/showInput")
    edge.send("winc/action", {"action": "quick-switch"})
    edge.error(rid, -32004, "cancelled")
    _, seen = until_render(edge)
    assert any("无法输入项目别名" in n["message"] for n in notes_by_method(seen, "winc/notify") if n["level"] == "error"), seen
    rid, params = edge.expect_request("winc/showPick")
    assert params["title"] == "打开项目", params
    edge.reply(rid, {})

    edge.send("winc/exit", {})
    edge.p.wait(timeout=5)
    assert edge.p.stderr.read().decode(errors="replace").strip() == ""

    # 18. malformed frame tolerance, open error codes, quick-switch failures and >1000 guard
    host = Proc(data)
    host.send(
        "winc/initialize",
        {
            "protocol": 1,
            "version": "0.4.0",
            "capabilities": {},
            "plugin": "zhengqiaowang.winc-projects-manager",
            "locale": "en-US",
            "settings": {},
            "workspace": None,
            "folders": [],
            "window": 1,
        },
    )
    assert host.expect_notify("winc/setStatus")["text"] is None
    rid, _ = host.expect_request("winc/getProjects")
    host.reply(rid, {"projects": []})
    host.raw(b"Content-Length: 3\r\n\r\n{!!")
    host.send("winc/pageOpened", {"page": "projects", "tab": 2})
    nodes = host.expect_notify("winc/render", lambda p: p.get("page") == "projects")["nodes"]
    assert find("filter", nodes) is not None
    remote_id = find("tree.main", nodes)["items"][0]["items"][0]["id"]
    for code, needle in [
        (-32004, "timed out"),
        (-32007, "not a folder"),
        (-32010, "Permission"),
        (-32602, "Invalid parameters"),
        (-1, "Open failed (-1)"),
    ]:
        host.send("winc/change", {"page": "projects", "id": "tree.main", "property": "selected", "value": remote_id})
        until_render(host)
        host.send("winc/click", {"page": "projects", "tab": 2, "id": "open_new"})
        rid, params = host.expect_request("winc/openFolder")
        assert params == {"remote": {"host": "me@build", "path": "/srv/app"}, "newWindow": True}, params
        host.error(rid, code, "boom")
        _, seen = until_render(host)
        errors = [n for n in notes_by_method(seen, "winc/notify") if n.get("level") == "error"]
        assert any(needle in n["message"] for n in errors), (code, seen)

    # A non-selection change produces no extra render before the next request.
    host.send("winc/change", {"page": "projects", "id": "tree.main", "property": "expanded", "value": False})
    host.send("winc/statusClicked", {"id": "current"})
    rid, params = host.expect_request("winc/showPick")
    assert params["title"] == "Open Project", params
    host.reply(rid, {"index": 999})
    host.send("winc/action", {"action": "quick-switch"})
    rid, _ = host.expect_request("winc/showPick")
    host.error(rid, -32004, "timeout")
    note = host.expect_notify("winc/notify")
    assert note["level"] == "error" and "press Ctrl+Alt+P again" in note["message"], note

    many = ','.join(
        '{"alias":"p%d","path":%s}' % (i, json.dumps(LOCAL_PATH.rstrip("/\\") + "/p%d" % i))
        for i in range(1001)
    )
    with open(data, "w", encoding="utf-8") as fh:
        fh.write('{"version":1,"projects":[' + many + "]}")
    host.send("winc/click", {"page": "projects", "tab": 2, "id": "reload"})
    until_render(host)
    note = host.expect_notify("winc/notify")
    assert note["message"] == "Reloaded projects.json", note
    host.send("winc/action", {"action": "quick-switch"})
    note = host.expect_notify("winc/notify")
    assert note["level"] == "error" and "More than 1000 projects" in note["message"], note
    host.send("winc/exit", {})
    host.p.wait(timeout=5)
    host_err = host.p.stderr.read().decode(errors="replace")
    assert host_err.count("ignoring unreadable message") == 1, host_err
    assert "failed to send" not in host_err and "failed to read" not in host_err, host_err

    # 19. collapse, filter, selection pruning and tooltip placement
    inter = Proc(recent_data)
    inter.send(
        "winc/initialize",
        {
            "protocol": 1,
            "version": "0.4.0",
            "capabilities": {},
            "plugin": "zhengqiaowang.winc-projects-manager",
            "locale": "zh-CN",
            "settings": {},
            "workspace": None,
            "folders": [],
            "window": 1,
        },
    )
    assert inter.expect_notify("winc/setStatus")["text"] is None
    rid, _ = inter.expect_request("winc/getProjects")
    inter.reply(rid, {"projects": initial_recent})
    inter.send("winc/pageOpened", {"page": "projects", "tab": 2})
    nodes = inter.expect_notify("winc/render", lambda p: p.get("page") == "projects")["nodes"]
    assert "别名、分组和标签可在 projects.json 中直接修改" in find("edit_data", nodes)["tooltip"]
    unsaved_item = find("tree.recent", nodes)["items"][1]
    assert "不会自动写入 projects.json" in unsaved_item["tooltip"]
    unsaved_id = unsaved_item["id"]

    inter.send("winc/click", {"page": "projects", "tab": 2, "id": "toggle_recent"})
    nodes, _ = until_render(inter)
    assert find("tree.recent", nodes) is None
    inter.send("winc/click", {"page": "projects", "tab": 2, "id": "tree.recent", "item": unsaved_id})
    nodes, _ = until_render(inter)
    assert find("detail", nodes) is not None and find("tree.recent", nodes) is None
    inter.send("winc/click", {"page": "projects", "tab": 2, "id": "toggle_recent"})
    nodes, _ = until_render(inter)
    assert find("tree.recent", nodes)["selected"] == unsaved_id

    inter.send("winc/input", {"page": "projects", "id": "filter", "value": "本地"})
    nodes, _ = until_render(inter)
    assert find("detail", nodes) is None
    assert len(find("tree.recent", nodes)["items"]) == 1
    inter.send("winc/input", {"page": "projects", "id": "filter", "value": ""})
    nodes, _ = until_render(inter)
    assert find("detail", nodes) is not None

    inter.send("winc/projectsChanged", {"projects": [initial_recent[0]]})
    nodes, _ = until_render(inter)
    assert find("detail", nodes) is None
    assert find("tree.recent", nodes)["selected"] is None
    inter.send("winc/exit", {})
    inter.p.wait(timeout=5)
    assert inter.p.stderr.read().decode(errors="replace").strip() == ""

    print("smoke test passed (zh-CN + en-US)")


if __name__ == "__main__":
    main()
