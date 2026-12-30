//! 通过内存通道驱动完整事件流，覆盖 App 的交互、异常与状态流转。

use super::App;
use crate::i18n::Lang;
use crate::model::{project_item_id, recent_item_id, Location};
use crate::rpc::{Channel, RpcError};
use crate::test_support;
use crate::ui::{PAGE, RECENT_TREE_ID, TREE_ID};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

struct MockChannel {
    results: VecDeque<Result<Value, RpcError>>,
    notifications: Vec<(String, Value)>,
    requests: Vec<(String, Value)>,
}

impl MockChannel {
    fn new() -> Self {
        Self {
            results: VecDeque::new(),
            notifications: Vec::new(),
            requests: Vec::new(),
        }
    }

    fn result(&mut self, value: Value) {
        self.results.push_back(Ok(value));
    }

    fn error(&mut self, code: i64, message: &str) {
        self.results.push_back(Err(RpcError {
            code,
            message: message.to_string(),
        }));
    }

    fn notifications(&self, method: &str) -> Vec<Value> {
        self.notifications
            .iter()
            .filter(|(name, _)| name == method)
            .map(|(_, params)| params.clone())
            .collect()
    }

    fn requests(&self, method: &str) -> Vec<Value> {
        self.requests
            .iter()
            .filter(|(name, _)| name == method)
            .map(|(_, params)| params.clone())
            .collect()
    }
}

impl Channel for MockChannel {
    fn notify(&mut self, method: &str, params: Value) {
        self.notifications.push((method.to_string(), params));
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value, RpcError> {
        self.requests.push((method.to_string(), params));
        self.results.pop_front().unwrap_or_else(|| {
            Err(RpcError {
                code: -1,
                message: format!("unexpected request: {method}"),
            })
        })
    }
}

fn temp_file(tag: &str) -> PathBuf {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = env::temp_dir().join(format!("wpm-app-test-{tag}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir.join("projects.json")
}

fn write_doc(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn dispatch(app: &mut App<MockChannel>, method: &str, params: Value) {
    app.dispatch(&json!({"method": method, "params": params}));
}

fn click(app: &mut App<MockChannel>, id: &str) {
    dispatch(app, "winc/click", json!({"page": PAGE, "tab": 2, "id": id}));
}

fn open_page(app: &mut App<MockChannel>) {
    dispatch(app, "winc/pageOpened", json!({"page": PAGE, "tab": 2}));
}

fn last_render(app: &App<MockChannel>) -> Option<Value> {
    app.rpc
        .notifications
        .iter()
        .rev()
        .find(|(method, _)| method == "winc/render")
        .map(|(_, params)| params.clone())
}

fn render_count(app: &App<MockChannel>) -> usize {
    app.rpc.notifications("winc/render").len()
}

fn status_text(app: &App<MockChannel>) -> Option<String> {
    app.rpc
        .notifications("winc/setStatus")
        .last()
        .and_then(|params| params["text"].as_str())
        .map(str::to_string)
}

fn notify_messages(app: &App<MockChannel>, level: &str) -> Vec<String> {
    app.rpc
        .notifications("winc/notify")
        .into_iter()
        .filter(|params| params["level"] == level)
        .map(|params| params["message"].as_str().unwrap_or("").to_string())
        .collect()
}

fn find_node<'a>(value: &'a Value, id: &str) -> Option<&'a Value> {
    if let Some(list) = value.as_array() {
        return list.iter().find_map(|child| find_node(child, id));
    }
    if value.get("id").and_then(Value::as_str) == Some(id) {
        return Some(value);
    }
    for key in ["children", "items"] {
        if let Some(list) = value.get(key).and_then(Value::as_array) {
            for child in list {
                if let Some(found) = find_node(child, id) {
                    return Some(found);
                }
            }
        }
    }
    None
}

fn render_node(app: &App<MockChannel>, id: &str) -> Option<Value> {
    last_render(app).and_then(|render| find_node(&render["nodes"], id).cloned())
}

fn harness(
    locale: &str,
    workspace: Value,
    get_projects: Result<Value, RpcError>,
) -> (App<MockChannel>, PathBuf) {
    let mut channel = MockChannel::new();
    match get_projects {
        Ok(value) => channel.result(value),
        Err(error) => channel.results.push_back(Err(error)),
    }
    let mut app = App::with_channel(channel);
    app.data_path = temp_file(locale);
    assert!(!app.data_path.exists());
    dispatch(
        &mut app,
        "winc/initialize",
        json!({
            "locale": locale,
            "settings": {"defaultOpenMode": "newWindow"},
            "workspace": workspace,
        }),
    );
    let path = app.data_path.clone();
    (app, path)
}

fn sample_doc() -> String {
    format!(
        r#"{{"version":1,"projects":[
            {{"alias":"Demo","group":"Work","tags":["c++"],"path":{}}},
            {{"alias":"Server","remote":{{"host":"me@build","path":"/srv/app"}}}}
        ]}}"#,
        test_support::local_path_json("work/demo")
    )
}

fn sample_recent() -> Value {
    json!({"projects": [
        {"path": test_support::local_path("work/demo"), "remote": null, "name": "Demo", "pinned": true, "window": 2},
        {"path": test_support::local_path("work/unsaved"), "remote": null, "name": "Unsaved", "pinned": false, "window": null}
    ]})
}

#[test]
fn initialize_uses_locale_settings_and_get_projects() {
    let (app, _) = harness(
        "zh-CN",
        json!({"path": test_support::local_path("work/demo"), "remote": null}),
        Ok(sample_recent()),
    );
    assert_eq!(app.lang, Lang::Zh);
    assert_eq!(app.recent.len(), 2);
    assert_eq!(
        app.rpc.requests("winc/getProjects"),
        vec![json!({"watch": true})]
    );
    // 初始化时数据文件尚不存在，当前工作区还不是已保存项目，状态栏清空。
    let status = &app.rpc.notifications("winc/setStatus")[0];
    assert_eq!(status["text"], Value::Null);
    assert_eq!(status["id"], "current");
}

#[test]
fn initialize_survives_get_projects_error_and_allows_main_flow() {
    let (mut app, path) = harness(
        "en-US",
        json!({"path": test_support::local_path("work/demo"), "remote": null}),
        Err(RpcError {
            code: -32601,
            message: "no getProjects".into(),
        }),
    );
    assert!(app.recent.is_empty());
    assert_eq!(status_text(&app).as_deref(), None);
    open_page(&mut app);
    assert!(render_node(&app, "save_current").is_some());
    assert!(render_node(&app, "filter").is_some());

    app.rpc.result(json!({"value": "Demo"}));
    click(&mut app, "save_current");
    assert!(path.exists());
    assert_eq!(status_text(&app).as_deref(), Some("Project: Demo"));
}

#[test]
fn page_events_only_affect_projects_page() {
    let (mut app, _) = harness("zh-CN", Value::Null, Ok(json!({"projects": []})));
    dispatch(&mut app, "winc/pageOpened", json!({"page": "other"}));
    assert_eq!(render_count(&app), 0);
    dispatch(
        &mut app,
        "winc/click",
        json!({"page": "other", "id": "save_current"}),
    );
    assert!(app.rpc.requests("winc/showInput").is_empty());

    open_page(&mut app);
    assert_eq!(render_count(&app), 1);
    dispatch(&mut app, "winc/pageClosed", json!({"page": "other"}));
    assert_eq!(render_count(&app), 1);
    dispatch(&mut app, "winc/projectsChanged", sample_recent());
    assert_eq!(render_count(&app), 2);

    dispatch(&mut app, "winc/pageClosed", json!({"page": PAGE}));
    dispatch(&mut app, "winc/projectsChanged", sample_recent());
    assert_eq!(render_count(&app), 2);
    assert_eq!(app.recent.len(), 2);
}

#[test]
fn settings_changed_updates_quick_switch_open_mode() {
    let (mut app, path) = harness("zh-CN", Value::Null, Ok(json!({"projects": []})));
    write_doc(&path, &sample_doc());
    dispatch(
        &mut app,
        "winc/settingsChanged",
        json!({"settings": {"defaultOpenMode": "currentWindow"}}),
    );
    assert!(!app.default_new_window);
    app.rpc.result(json!({"index": 0}));
    dispatch(&mut app, "winc/action", json!({"action": "quick-switch"}));
    assert_eq!(
        app.rpc.requests("winc/openFolder")[0],
        json!({"path": test_support::local_path("work/demo"), "newWindow": false})
    );

    dispatch(&mut app, "winc/settingsChanged", json!({}));
    assert!(app.default_new_window);
}

#[test]
fn workspace_changed_reloads_data_and_prunes_selection() {
    let (mut app, path) = harness("zh-CN", Value::Null, Ok(json!({"projects": []})));
    write_doc(&path, &sample_doc());
    open_page(&mut app);
    let demo = project_item_id(&app.doc.projects[0]);
    app.selected = Some(demo.clone());

    dispatch(
        &mut app,
        "winc/workspaceChanged",
        json!({"path": null, "remote": {"host": "me@build", "path": "/srv/app"}}),
    );
    assert_eq!(status_text(&app).as_deref(), Some("项目：Server"));
    assert_eq!(render_node(&app, TREE_ID).unwrap()["selected"], demo);
    let tree = render_node(&app, TREE_ID).unwrap();
    let groups = tree["items"].as_array().unwrap();
    assert_eq!(groups[1]["items"][0]["text"], "• Server");

    // 数据文件变化后切换到未保存路径，旧选中应被清理。
    write_doc(&path, r#"{"version":1,"projects":[]}"#);
    dispatch(
        &mut app,
        "winc/workspaceChanged",
        json!({"path": test_support::local_path("work/new"), "remote": null}),
    );
    assert_eq!(status_text(&app).as_deref(), None);
    assert!(render_node(&app, TREE_ID).is_none());
}

#[test]
fn projects_changed_updates_recent_and_prunes_selection() {
    let (mut app, _) = harness("zh-CN", Value::Null, Ok(json!({"projects": []})));
    open_page(&mut app);
    let id = recent_item_id(&Location::Local {
        path: test_support::local_path("work/unsaved"),
    });
    dispatch(&mut app, "winc/projectsChanged", sample_recent());
    dispatch(
        &mut app,
        "winc/click",
        json!({"page": PAGE, "id": RECENT_TREE_ID, "item": id}),
    );
    assert_eq!(app.selected.as_deref(), Some(id.as_str()));
    assert!(render_node(&app, "detail").is_some());

    dispatch(&mut app, "winc/projectsChanged", json!({"projects": []}));
    assert_eq!(app.selected, None);
    assert!(render_node(&app, RECENT_TREE_ID).is_none());
    assert!(render_node(&app, "detail").is_none());
}

#[test]
fn input_filters_and_ignores_unrelated_events() {
    let (mut app, path) = harness("zh-CN", Value::Null, Ok(sample_recent()));
    write_doc(&path, &sample_doc());
    open_page(&mut app);
    let before = render_count(&app);

    dispatch(
        &mut app,
        "winc/input",
        json!({"page": "other", "id": "filter", "value": "x"}),
    );
    dispatch(
        &mut app,
        "winc/input",
        json!({"page": PAGE, "id": "other", "value": "x"}),
    );
    assert_eq!(render_count(&app), before);

    dispatch(
        &mut app,
        "winc/input",
        json!({"page": PAGE, "id": "filter", "value": "c++"}),
    );
    assert_eq!(render_count(&app), before + 1);
    assert_eq!(render_node(&app, "filter").unwrap()["value"], "c++");
    assert!(render_node(&app, RECENT_TREE_ID).is_none());

    dispatch(
        &mut app,
        "winc/input",
        json!({"page": PAGE, "id": "filter", "value": "c++"}),
    );
    assert_eq!(render_count(&app), before + 1);

    dispatch(
        &mut app,
        "winc/input",
        json!({"page": PAGE, "id": "filter", "value": ""}),
    );
    assert!(render_node(&app, RECENT_TREE_ID).is_some());
}

#[test]
fn toggle_recent_collapse_and_expand() {
    let (mut app, _) = harness("zh-CN", Value::Null, Ok(sample_recent()));
    open_page(&mut app);
    assert!(render_node(&app, RECENT_TREE_ID).is_some());
    assert!(render_node(&app, "toggle_recent").unwrap()["text"]
        .as_str()
        .unwrap()
        .starts_with("▾"));

    click(&mut app, "toggle_recent");
    assert!(app.recent_collapsed);
    assert!(render_node(&app, RECENT_TREE_ID).is_none());
    assert!(render_node(&app, "toggle_recent").unwrap()["text"]
        .as_str()
        .unwrap()
        .starts_with("▸"));

    // 折叠状态下选中最近项目，详情卡仍然保留在列表上方。
    let id = recent_item_id(&Location::Local {
        path: test_support::local_path("work/unsaved"),
    });
    dispatch(
        &mut app,
        "winc/click",
        json!({"page": PAGE, "id": RECENT_TREE_ID, "item": id}),
    );
    assert_eq!(app.selected.as_deref(), Some(id.as_str()));
    assert!(render_node(&app, "detail").is_some());
    assert!(render_node(&app, RECENT_TREE_ID).is_none());

    click(&mut app, "toggle_recent");
    assert!(!app.recent_collapsed);
    let tree = render_node(&app, RECENT_TREE_ID).unwrap();
    assert_eq!(tree["selected"], id);
}

#[test]
fn click_tree_and_change_selected_update_selection_but_ignore_other_properties() {
    let (mut app, path) = harness("zh-CN", Value::Null, Ok(json!({"projects": []})));
    write_doc(&path, &sample_doc());
    open_page(&mut app);
    let demo = project_item_id(&app.doc.projects[0]);
    let before = render_count(&app);

    dispatch(
        &mut app,
        "winc/change",
        json!({"page": PAGE, "id": TREE_ID, "property": "expanded", "value": false}),
    );
    dispatch(
        &mut app,
        "winc/change",
        json!({"page": PAGE, "id": "other", "property": "selected", "value": demo}),
    );
    assert_eq!(render_count(&app), before);

    dispatch(
        &mut app,
        "winc/click",
        json!({"page": PAGE, "id": TREE_ID, "item": demo}),
    );
    assert_eq!(app.selected.as_deref(), Some(demo.as_str()));
    assert!(render_node(&app, "detail").is_some());

    let group = crate::model::group_item_id(Some("Work"));
    dispatch(
        &mut app,
        "winc/change",
        json!({"page": PAGE, "id": TREE_ID, "property": "selected", "value": group}),
    );
    assert_eq!(app.selected.as_deref(), Some(group.as_str()));
    assert!(render_node(&app, "detail").is_none());
}

#[test]
fn save_current_covers_all_outcomes() {
    // 1) 无工作区
    let (mut app, path) = harness("zh-CN", Value::Null, Ok(json!({"projects": []})));
    open_page(&mut app);
    click(&mut app, "save_current");
    assert!(app.rpc.requests("winc/showInput").is_empty());
    assert!(notify_messages(&app, "info")
        .iter()
        .any(|m| m.contains("没有打开文件夹")));
    assert!(!path.exists());

    // 2) 数据文件损坏时拒绝保存
    write_doc(&path, "{ broken");
    dispatch(
        &mut app,
        "winc/workspaceChanged",
        json!({"path": test_support::local_path("work/demo"), "remote": null}),
    );
    click(&mut app, "save_current");
    assert!(app.rpc.requests("winc/showInput").is_empty());
    assert!(notify_messages(&app, "error")
        .iter()
        .any(|m| m.contains("暂时无法保存")));
    assert_eq!(fs::read_to_string(&path).unwrap(), "{ broken");

    // 3) 正常保存 + 重复保存直接选中，不重复弹窗
    write_doc(&path, r#"{"version":1,"projects":[]}"#);
    let (mut app, path) = harness(
        "zh-CN",
        json!({"path": test_support::local_path("work/demo"), "remote": null}),
        Ok(json!({"projects": []})),
    );
    open_page(&mut app);
    let input = {
        app.rpc.result(json!({"value": " 我的项目 "}));
        click(&mut app, "save_current");
        app.rpc.requests("winc/showInput").last().unwrap().clone()
    };
    assert_eq!(input["value"], "demo");
    let saved: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved["projects"][0]["alias"], "我的项目");
    assert_eq!(
        saved["projects"][0]["path"],
        test_support::local_path("work/demo")
    );
    assert_eq!(status_text(&app).as_deref(), Some("项目：我的项目"));
    assert_eq!(
        render_node(&app, TREE_ID).unwrap()["selected"].as_str(),
        app.selected.as_deref()
    );
    let before = app.rpc.requests("winc/showInput").len();
    click(&mut app, "save_current");
    assert_eq!(app.rpc.requests("winc/showInput").len(), before);
    assert!(notify_messages(&app, "info")
        .iter()
        .any(|m| m.contains("项目已存在")));
}

#[test]
fn save_current_handles_cancel_input_error_and_race() {
    let local = json!({"path": test_support::local_path("work/demo"), "remote": null});

    // 弹窗取消：没有 value，不写入。
    let (mut app, path) = harness("zh-CN", local.clone(), Ok(json!({"projects": []})));
    open_page(&mut app);
    app.rpc.result(json!({}));
    click(&mut app, "save_current");
    assert!(!path.exists());

    // showInput 报错：给出错误提示，不写入。
    let (mut app, path) = harness("zh-CN", local.clone(), Ok(json!({"projects": []})));
    open_page(&mut app);
    app.rpc.error(-32004, "timeout");
    click(&mut app, "save_current");
    assert!(notify_messages(&app, "error")
        .iter()
        .any(|m| m.contains("无法输入项目别名")));
    assert!(!path.exists());

    // 空别名回退到默认别名。
    let (mut app, path) = harness("en-US", local.clone(), Ok(json!({"projects": []})));
    open_page(&mut app);
    app.rpc.result(json!({"value": " "}));
    click(&mut app, "save_current");
    let saved: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved["projects"][0]["alias"], "demo");

    // 弹窗期间另一个窗口写入了同位置项目：检测竞态，不覆盖。
    let (mut app, path) = harness("zh-CN", local.clone(), Ok(json!({"projects": []})));
    open_page(&mut app);
    app.rpc.result(json!({"value": "新别名"}));
    // 在 showInput 响应之前外部写入文件。
    write_doc(&path, &sample_doc());
    click(&mut app, "save_current");
    let saved: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved["projects"].as_array().unwrap().len(), 2);
    assert!(notify_messages(&app, "info")
        .iter()
        .any(|m| m.contains("项目已存在：Demo")));
    assert_eq!(
        app.selected.as_deref(),
        Some(project_item_id(&app.doc.projects[0]).as_str())
    );
}

#[test]
fn save_current_reports_write_failure_and_rolls_back() {
    let (mut app, _) = harness(
        "zh-CN",
        json!({"path": test_support::local_path("work/demo"), "remote": null}),
        Ok(json!({"projects": []})),
    );
    // 让临时文件路径是一个已存在的目录，使写入失败。
    fs::create_dir_all(app.data_path.parent().unwrap()).unwrap();
    fs::create_dir_all(format!("{}.tmp", app.data_path.display())).unwrap();
    open_page(&mut app);
    app.rpc.result(json!({"value": "Demo"}));
    click(&mut app, "save_current");
    assert!(notify_messages(&app, "error")
        .iter()
        .any(|m| m.contains("保存失败")));
    assert!(app.doc.projects.is_empty());
    assert_eq!(app.selected, None);
}

#[test]
fn open_selected_requires_selection_and_honors_error_state() {
    let (mut app, path) = harness("zh-CN", Value::Null, Ok(json!({"projects": []})));
    open_page(&mut app);
    click(&mut app, "open_new");
    assert!(app.rpc.requests("winc/openFolder").is_empty());
    assert!(notify_messages(&app, "info")
        .iter()
        .any(|m| m.contains("先在列表中选择一个项目")));

    write_doc(&path, &sample_doc());
    write_doc(&path, "{ broken");
    click(&mut app, "reload");
    app.selected = Some("p:fake".into());
    click(&mut app, "open_current");
    assert!(app.rpc.requests("winc/openFolder").is_empty());
    assert!(notify_messages(&app, "error")
        .iter()
        .any(|m| m.contains("无法打开项目")));
}

#[test]
fn open_selected_supports_saved_local_remote_and_recent() {
    let (mut app, path) = harness("zh-CN", Value::Null, Ok(sample_recent()));
    write_doc(&path, &sample_doc());
    open_page(&mut app);

    let demo = project_item_id(&app.doc.projects[0]);
    app.selected = Some(demo);
    click(&mut app, "open_new");
    assert_eq!(
        app.rpc.requests("winc/openFolder").last().unwrap(),
        &json!({"path": test_support::local_path("work/demo"), "newWindow": true})
    );

    let server = project_item_id(&app.doc.projects[1]);
    app.selected = Some(server);
    click(&mut app, "open_current");
    assert_eq!(
        app.rpc.requests("winc/openFolder").last().unwrap(),
        &json!({"remote": {"host": "me@build", "path": "/srv/app"}, "newWindow": false})
    );

    let recent = recent_item_id(&Location::Local {
        path: test_support::local_path("work/unsaved"),
    });
    dispatch(
        &mut app,
        "winc/click",
        json!({"page": PAGE, "id": RECENT_TREE_ID, "item": recent}),
    );
    click(&mut app, "open_new");
    assert_eq!(
        app.rpc.requests("winc/openFolder").last().unwrap(),
        &json!({"path": test_support::local_path("work/unsaved"), "newWindow": true})
    );
}

#[test]
fn open_folder_errors_are_reported() {
    let (mut app, path) = harness("en-US", Value::Null, Ok(json!({"projects": []})));
    write_doc(&path, &sample_doc());
    open_page(&mut app);
    let demo = project_item_id(&app.doc.projects[0]);
    app.selected = Some(demo);
    app.rpc.error(-32602, "bad params");
    click(&mut app, "open_new");
    assert!(notify_messages(&app, "error")
        .iter()
        .any(|m| m.contains("Invalid parameters for opening")));
}

#[test]
fn edit_data_and_reload_work_in_normal_and_error_state() {
    let (mut app, path) = harness("zh-CN", Value::Null, Ok(json!({"projects": []})));
    open_page(&mut app);
    click(&mut app, "edit_data");
    assert!(path.exists());
    assert_eq!(
        app.rpc.notifications("winc/openFile")[0],
        json!({"path": path.to_string_lossy(), "view": "text"})
    );

    write_doc(&path, &sample_doc());
    click(&mut app, "reload");
    assert_eq!(app.doc.projects.len(), 2);
    assert!(notify_messages(&app, "info")
        .iter()
        .any(|m| m.contains("已重新加载")));

    write_doc(&path, "{ broken");
    click(&mut app, "reload");
    assert!(app.data_error.is_some());
    assert!(notify_messages(&app, "error")
        .iter()
        .any(|m| m.contains("解析失败")));
    click(&mut app, "edit_data");
    assert_eq!(app.rpc.notifications("winc/openFile").len(), 2);
}

#[test]
fn quick_switch_merges_recent_without_duplicates_and_marks_current() {
    let (mut app, path) = harness(
        "zh-CN",
        json!({"path": test_support::local_path("work/demo"), "remote": null}),
        Ok(sample_recent()),
    );
    write_doc(&path, &sample_doc());
    app.rpc.result(json!({"index": 2}));
    dispatch(&mut app, "winc/action", json!({"action": "quick-switch"}));
    let pick = &app.rpc.requests("winc/showPick")[0];
    let labels: Vec<&str> = pick["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["label"].as_str().unwrap())
        .collect();
    assert_eq!(labels, vec!["• Demo", "Server", "Unsaved"]);
    assert_eq!(pick["selected"], 0);
    assert!(pick["items"][2]["detail"]
        .as_str()
        .unwrap()
        .starts_with("Winc 最近项目"));
    assert_eq!(
        app.rpc.requests("winc/openFolder")[0],
        json!({"path": test_support::local_path("work/unsaved"), "newWindow": true})
    );
}

#[test]
fn quick_switch_via_status_bar_handles_empty_cancel_error_and_overflow() {
    let (mut app, path) = harness("zh-CN", Value::Null, Ok(json!({"projects": []})));
    open_page(&mut app);
    dispatch(&mut app, "winc/statusClicked", json!({"id": "other"}));
    assert!(app.rpc.requests("winc/showPick").is_empty());

    dispatch(&mut app, "winc/statusClicked", json!({"id": "current"}));
    assert!(app.rpc.requests("winc/showPick").is_empty());
    assert!(notify_messages(&app, "info")
        .iter()
        .any(|m| m.contains("还没有保存的项目")));

    write_doc(&path, &sample_doc());
    app.rpc.result(json!({"index": 99}));
    dispatch(&mut app, "winc/action", json!({"action": "quick-switch"}));
    assert!(app.rpc.requests("winc/openFolder").is_empty());

    app.rpc.error(-32004, "timeout");
    dispatch(&mut app, "winc/action", json!({"action": "quick-switch"}));
    assert!(notify_messages(&app, "error")
        .iter()
        .any(|m| m.contains("快捷切换响应超时，请再按一次 Ctrl+Alt+P")));

    let mut many = String::from(r#"{"version":1,"projects":["#);
    for i in 0..1001 {
        if i > 0 {
            many.push(',');
        }
        many.push_str(&format!(
            r#"{{"alias":"p{i}","path":{}}}"#,
            test_support::local_path_json(&format!("work/p{i}"))
        ));
    }
    many.push_str("]}");
    write_doc(&path, &many);
    let before = app.rpc.requests("winc/showPick").len();
    dispatch(&mut app, "winc/action", json!({"action": "quick-switch"}));
    assert_eq!(app.rpc.requests("winc/showPick").len(), before);
    assert!(notify_messages(&app, "error")
        .iter()
        .any(|m| m.contains("超过 1000")));
}

#[test]
fn quick_switch_refuses_when_data_file_is_broken() {
    let (mut app, path) = harness("en-US", Value::Null, Ok(json!({"projects": []})));
    write_doc(&path, "{ broken");
    dispatch(&mut app, "winc/action", json!({"action": "quick-switch"}));
    assert!(app.rpc.requests("winc/showPick").is_empty());
    assert!(notify_messages(&app, "error")
        .iter()
        .any(|m| m.contains("cannot switch projects")));
}
