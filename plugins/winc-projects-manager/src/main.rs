//! winc-projects-manager：Winc Code 插件的主进程，事件循环与各交互流程。

#[cfg(test)]
mod app_tests;
mod i18n;
mod model;
mod recent;
mod rpc;
mod store;
#[cfg(test)]
mod test_support;
mod ui;

use crate::i18n::{tr, Lang};
use crate::model::{
    display_order, group_item_id, group_projects, project_item_id, recent_item_id, Doc, Location,
    Project,
};
use crate::recent::{parse_recent, RecentProject};
use crate::rpc::{Channel, Rpc, RpcError};
use crate::ui::{
    clip_chars, current_project, switch_detail, View, BTN_EDIT, BTN_OPEN_CURRENT, BTN_OPEN_NEW,
    BTN_RELOAD, BTN_SAVE, BTN_TOGGLE_RECENT, FILTER_ID, PAGE, RECENT_TREE_ID, STATUS_ID, TREE_ID,
};
use serde_json::{json, Map, Value};
use std::path::PathBuf;

struct App<C: Channel> {
    rpc: C,
    lang: Lang,
    data_path: PathBuf,
    doc: Doc,
    data_error: Option<String>,
    workspace: Option<Location>,
    default_new_window: bool,
    /// Winc 的最近项目与各窗口打开的项目（只读）。
    recent: Vec<RecentProject>,
    /// 侧边栏搜索关键词。
    filter: String,
    /// 「Winc 最近项目」区块是否已折叠。
    recent_collapsed: bool,
    /// 当前在 tree 中选中的项 id（项目或分组）。
    selected: Option<String>,
    page_open: bool,
}

impl App<Rpc> {
    fn new() -> Self {
        Self::with_channel(Rpc::new())
    }
}

impl<C: Channel> App<C> {
    fn with_channel(rpc: C) -> Self {
        Self {
            rpc,
            lang: Lang::En,
            data_path: store::data_path(),
            doc: Doc::default(),
            data_error: None,
            workspace: None,
            default_new_window: true,
            recent: Vec::new(),
            filter: String::new(),
            recent_collapsed: false,
            selected: None,
            page_open: false,
        }
    }

    fn reload(&mut self) {
        match store::load(&self.data_path, self.lang) {
            Ok(doc) => {
                self.doc = doc;
                self.data_error = None;
            }
            Err(error) => {
                self.doc = Doc::default();
                self.data_error = Some(error);
            }
        }
    }

    fn prune_selection(&mut self) {
        let Some(selected) = self.selected.clone() else {
            return;
        };
        if self.data_error.is_some() {
            self.selected = None;
            return;
        }
        let project_ok = self
            .doc
            .projects
            .iter()
            .any(|project| project_item_id(project) == selected);
        let group_ok = group_projects(&self.doc.projects)
            .iter()
            .any(|group| group_item_id(group.name.as_deref()) == selected);
        let recent_ok = self
            .recent
            .iter()
            .any(|recent| recent_item_id(&recent.location) == selected);
        if !project_ok && !group_ok && !recent_ok {
            self.selected = None;
        }
    }

    fn current_project(&self) -> Option<&Project> {
        current_project(&self.doc.projects, self.workspace.as_ref())
    }

    fn update_status(&mut self) {
        let current = if self.data_error.is_some() {
            None
        } else {
            self.current_project().cloned()
        };
        match current {
            Some(project) => self.rpc.notify(
                "winc/setStatus",
                json!({
                    "id": STATUS_ID,
                    "text": tr!(
                        self.lang,
                        "项目：{alias}",
                        "Project: {alias}",
                        alias = project.alias
                    ),
                    "tooltip": project.location.display(),
                    "align": "left"
                }),
            ),
            None => self
                .rpc
                .notify("winc/setStatus", json!({"id": STATUS_ID, "text": null})),
        }
    }

    fn notify_info(&mut self, message: &str) {
        self.rpc.notify(
            "winc/notify",
            json!({"message": clip_chars(message, 400), "level": "info"}),
        );
    }

    fn notify_error(&mut self, message: &str) {
        self.rpc.notify(
            "winc/notify",
            json!({"message": clip_chars(message, 400), "level": "error"}),
        );
    }

    fn render_page(&mut self) {
        let nodes = ui::build_nodes(&View {
            projects: &self.doc.projects,
            recent: &self.recent,
            filter: &self.filter,
            recent_collapsed: self.recent_collapsed,
            workspace: self.workspace.as_ref(),
            selected: self.selected.as_deref(),
            error: self.data_error.as_deref(),
            lang: self.lang,
        });
        self.rpc
            .notify("winc/render", json!({"page": PAGE, "nodes": nodes}));
    }

    fn render_if_open(&mut self) {
        if self.page_open {
            self.render_page();
        }
    }

    // ---- 事件分发 ----

    fn dispatch(&mut self, message: &Value) {
        let Some(method) = message.get("method").and_then(Value::as_str) else {
            return;
        };
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        match method {
            "winc/initialize" => self.on_initialize(&params),
            "winc/settingsChanged" => {
                self.default_new_window = parse_default_new_window(params.get("settings"));
            }
            "winc/workspaceChanged" => {
                self.workspace = Location::from_host(&params);
                self.reload();
                self.prune_selection();
                self.update_status();
                self.render_if_open();
            }
            "winc/projectsChanged" => {
                self.recent = parse_recent(&params);
                self.prune_selection();
                self.render_if_open();
            }
            "winc/input" => self.on_input(&params),
            "winc/pageOpened" => {
                if params.get("page").and_then(Value::as_str) == Some(PAGE) {
                    self.page_open = true;
                    self.reload();
                    self.prune_selection();
                    self.render_page();
                }
            }
            "winc/pageClosed" => {
                if params.get("page").and_then(Value::as_str) == Some(PAGE) {
                    self.page_open = false;
                }
            }
            "winc/click" => self.on_click(&params),
            "winc/change" => self.on_change(&params),
            "winc/action"
                if params.get("action").and_then(Value::as_str) == Some("quick-switch") =>
            {
                self.quick_switch();
            }
            "winc/statusClicked" if params.get("id").and_then(Value::as_str) == Some(STATUS_ID) => {
                self.quick_switch();
            }
            _ => {}
        }
    }

    fn on_initialize(&mut self, params: &Value) {
        self.lang = params
            .get("locale")
            .and_then(Value::as_str)
            .map(Lang::from_locale)
            .unwrap_or(Lang::En);
        self.workspace = Location::from_host(params.get("workspace").unwrap_or(&Value::Null));
        self.default_new_window = parse_default_new_window(params.get("settings"));
        self.selected = None;
        self.page_open = false;
        self.reload();
        self.update_status();
        // 订阅 Winc 的最近项目与各窗口打开的项目；失败时保持空列表，不影响主流程。
        self.recent = match self.rpc.request("winc/getProjects", json!({"watch": true})) {
            Ok(value) => parse_recent(&value),
            Err(_) => Vec::new(),
        };
    }

    fn on_click(&mut self, params: &Value) {
        if params.get("page").and_then(Value::as_str) != Some(PAGE) {
            return;
        }
        let Some(id) = params.get("id").and_then(Value::as_str) else {
            return;
        };
        match id {
            TREE_ID => {
                if let Some(item) = params.get("item").and_then(Value::as_str) {
                    self.selected = Some(item.to_string());
                }
                self.reload();
                self.prune_selection();
                self.update_status();
                self.render_if_open();
            }
            BTN_SAVE => self.on_save_current(),
            BTN_OPEN_NEW => self.on_open_selected(true),
            BTN_OPEN_CURRENT => self.on_open_selected(false),
            BTN_EDIT => self.on_edit_data(),
            BTN_RELOAD => self.on_reload_clicked(),
            BTN_TOGGLE_RECENT => {
                self.recent_collapsed = !self.recent_collapsed;
                self.render_if_open();
            }
            RECENT_TREE_ID => self.on_recent_click(params),
            _ => {}
        }
    }

    fn on_recent_click(&mut self, params: &Value) {
        let Some(item) = params.get("item").and_then(Value::as_str) else {
            return;
        };
        if !self
            .recent
            .iter()
            .any(|recent| recent_item_id(&recent.location) == item)
        {
            return;
        }
        // 与已保存项目一致：先在上方固定信息卡展示详情，由用户选择打开方式。
        self.selected = Some(item.to_string());
        self.render_if_open();
    }

    fn on_input(&mut self, params: &Value) {
        if params.get("page").and_then(Value::as_str) != Some(PAGE) {
            return;
        }
        if params.get("id").and_then(Value::as_str) != Some(FILTER_ID) {
            return;
        }
        let value = params.get("value").and_then(Value::as_str).unwrap_or("");
        if self.filter == value {
            return;
        }
        self.filter = value.to_string();
        self.render_if_open();
    }

    fn on_change(&mut self, params: &Value) {
        if params.get("page").and_then(Value::as_str) != Some(PAGE) {
            return;
        }
        if !matches!(
            params.get("id").and_then(Value::as_str),
            Some(TREE_ID | RECENT_TREE_ID)
        ) {
            return;
        }
        if params.get("property").and_then(Value::as_str) != Some("selected") {
            // 展开/折叠由 Winc 本地维护，下次渲染重复 expanded: true 不会覆盖用户的选择。
            return;
        }
        self.selected = params
            .get("value")
            .and_then(Value::as_str)
            .map(str::to_string);
        self.reload();
        self.prune_selection();
        self.render_if_open();
    }

    // ---- 保存当前文件夹 ----

    fn on_save_current(&mut self) {
        self.reload();
        if let Some(error) = self.data_error.clone() {
            self.notify_error(&tr!(
                self.lang,
                "projects.json 有错误，暂时无法保存：{error}",
                "projects.json has an error, cannot save yet: {error}",
                error = error
            ));
            self.prune_selection();
            self.render_if_open();
            return;
        }
        let Some(workspace) = self.workspace.clone() else {
            self.notify_info(
                self.lang
                    .pick("当前窗口没有打开文件夹", "No folder is open in this window"),
            );
            self.render_if_open();
            return;
        };
        let key = workspace.key();
        if let Some(existing) = self
            .doc
            .projects
            .iter()
            .find(|project| project.location.key() == key)
        {
            let id = project_item_id(existing);
            let alias = existing.alias.clone();
            self.selected = Some(id);
            self.notify_info(&tr!(
                self.lang,
                "项目已存在：{alias}",
                "Project already exists: {alias}",
                alias = alias
            ));
            self.render_if_open();
            return;
        }

        let default_alias = workspace.default_alias();
        let reply = self.rpc.request(
            "winc/showInput",
            json!({
                "title": self.lang.pick(
                    "保存当前文件夹为项目",
                    "Save Current Folder as Project"
                ),
                "value": default_alias,
                "placeholder": self.lang.pick("项目别名", "Project alias")
            }),
        );
        let raw = match reply {
            Ok(value) => match value.get("value").and_then(Value::as_str) {
                Some(text) => text.trim().to_string(),
                None => return,
            },
            Err(error) => {
                self.notify_error(&tr!(
                    self.lang,
                    "无法输入项目别名：{message}",
                    "Cannot ask for the project alias: {message}",
                    message = error.message
                ));
                self.render_if_open();
                return;
            }
        };
        let alias = if raw.is_empty() { default_alias } else { raw };

        // 弹窗期间其他窗口可能改过文件，重新读取后再写入。
        self.reload();
        if let Some(error) = self.data_error.clone() {
            self.notify_error(&tr!(
                self.lang,
                "projects.json 有错误，暂时无法保存：{error}",
                "projects.json has an error, cannot save yet: {error}",
                error = error
            ));
            self.prune_selection();
            self.render_if_open();
            return;
        }
        if let Some(existing) = self
            .doc
            .projects
            .iter()
            .find(|project| project.location.key() == key)
        {
            let id = project_item_id(existing);
            let existing_alias = existing.alias.clone();
            self.selected = Some(id);
            self.notify_info(&tr!(
                self.lang,
                "项目已存在：{alias}",
                "Project already exists: {alias}",
                alias = existing_alias
            ));
            self.render_if_open();
            return;
        }

        let project = Project {
            alias,
            group: None,
            tags: Vec::new(),
            location: workspace,
            extra: Map::new(),
        };
        let id = project_item_id(&project);
        let saved_alias = project.alias.clone();
        self.doc.projects.push(project);
        if let Err(error) = store::save(&self.data_path, &self.doc, self.lang) {
            self.doc.projects.pop();
            self.notify_error(&tr!(
                self.lang,
                "保存失败：{error}",
                "Save failed: {error}",
                error = error
            ));
            self.render_if_open();
            return;
        }
        self.selected = Some(id);
        self.notify_info(&tr!(
            self.lang,
            "已保存项目：{alias}",
            "Saved project: {alias}",
            alias = saved_alias
        ));
        self.update_status();
        self.render_if_open();
    }

    // ---- 打开项目 ----

    /// 当前选中的打开目标：已保存项目或 Winc 最近项目。
    fn selected_open_target(&self) -> Option<Project> {
        let selected = self.selected.as_deref()?;
        if let Some(project) = self
            .doc
            .projects
            .iter()
            .find(|project| project_item_id(project) == selected)
        {
            return Some(project.clone());
        }
        let recent = self
            .recent
            .iter()
            .find(|recent| recent_item_id(&recent.location) == selected)?;
        Some(Project {
            alias: recent.name.clone(),
            group: None,
            tags: Vec::new(),
            location: recent.location.clone(),
            extra: Map::new(),
        })
    }

    fn on_open_selected(&mut self, new_window: bool) {
        self.reload();
        self.prune_selection();
        if let Some(error) = self.data_error.clone() {
            self.notify_error(&tr!(
                self.lang,
                "projects.json 有错误，无法打开项目：{error}",
                "projects.json has an error, cannot open the project: {error}",
                error = error
            ));
            self.render_if_open();
            return;
        }
        let Some(project) = self.selected_open_target() else {
            self.notify_info(self.lang.pick(
                "请先在列表中选择一个项目",
                "Select a project in the list first",
            ));
            self.render_if_open();
            return;
        };
        self.open_project(&project, new_window);
    }

    fn open_project(&mut self, project: &Project, new_window: bool) {
        let params = match &project.location {
            Location::Local { path } => {
                json!({"path": path, "newWindow": new_window})
            }
            Location::Remote { host, path } => {
                json!({"remote": {"host": host, "path": path}, "newWindow": new_window})
            }
        };
        match self.rpc.request("winc/openFolder", params) {
            Ok(_) => {}
            Err(error) => {
                self.notify_error(&open_error(&error, self.lang));
                self.render_if_open();
            }
        }
    }

    // ---- 数据文件与刷新 ----

    fn on_edit_data(&mut self) {
        self.reload();
        if let Err(error) = store::ensure_exists(&self.data_path, self.lang) {
            self.notify_error(&tr!(
                self.lang,
                "无法创建数据文件：{error}",
                "Cannot create the data file: {error}",
                error = error
            ));
            self.render_if_open();
            return;
        }
        let path = self.data_path.to_string_lossy().into_owned();
        self.rpc
            .notify("winc/openFile", json!({"path": path, "view": "text"}));
        self.render_if_open();
    }

    fn on_reload_clicked(&mut self) {
        self.reload();
        self.prune_selection();
        self.update_status();
        self.render_if_open();
        match self.data_error.clone() {
            Some(error) => self.notify_error(&tr!(
                self.lang,
                "projects.json 解析失败：{error}",
                "Failed to parse projects.json: {error}",
                error = error
            )),
            None => self.notify_info(
                self.lang
                    .pick("已重新加载 projects.json", "Reloaded projects.json"),
            ),
        }
    }

    // ---- 快速切换 ----

    fn quick_switch(&mut self) {
        self.reload();
        self.prune_selection();
        if let Some(error) = self.data_error.clone() {
            self.notify_error(&tr!(
                self.lang,
                "projects.json 有错误，无法切换项目：{error}",
                "projects.json has an error, cannot switch projects: {error}",
                error = error
            ));
            self.render_if_open();
            return;
        }
        let mut ordered: Vec<Project> = display_order(&self.doc.projects)
            .into_iter()
            .cloned()
            .collect();
        let recent_group = self.lang.pick("Winc 最近项目", "Recent in Winc");
        for recent in &self.recent {
            let key = recent.location.key();
            if ordered.iter().any(|project| project.location.key() == key) {
                continue;
            }
            ordered.push(Project {
                alias: recent.name.clone(),
                group: Some(recent_group.to_string()),
                tags: Vec::new(),
                location: recent.location.clone(),
                extra: Map::new(),
            });
        }
        if ordered.is_empty() {
            self.notify_info(self.lang.pick(
                "还没有保存的项目，Winc 也没有最近项目",
                "No saved projects and no recent projects in Winc",
            ));
            self.render_if_open();
            return;
        }
        if ordered.len() > 1000 {
            self.notify_error(self.lang.pick(
                "项目数量超过 1000，快速切换无法列出全部项目；请使用侧边栏",
                "More than 1000 projects: Quick Switch cannot list them all. Use the sidebar instead.",
            ));
            return;
        }
        let current_key = self.current_project().map(|project| project.location.key());
        let selected = current_key.as_ref().and_then(|key| {
            ordered
                .iter()
                .position(|project| project.location.key() == *key)
        });
        let items: Vec<Value> = ordered
            .iter()
            .map(|project| {
                let key = project.location.key();
                let is_current = current_key.as_deref() == Some(key.as_str());
                let label = if is_current {
                    format!("• {}", clip_chars(&project.alias, 198))
                } else {
                    clip_chars(&project.alias, 200)
                };
                let detail = switch_detail(project, self.lang);
                let mut item = json!({"label": label});
                if !detail.is_empty() {
                    item["detail"] = json!(detail);
                }
                item
            })
            .collect();
        let mut params = json!({
            "title": self.lang.pick("打开项目", "Open Project"),
            "items": items,
            "placeholder": self.lang.pick(
                "按名称、分组、标签或路径筛选",
                "Filter by name, group, tag or path"
            )
        });
        if let Some(index) = selected {
            params["selected"] = json!(index);
        }
        match self.rpc.request("winc/showPick", params) {
            Ok(value) => {
                let Some(index) = value.get("index").and_then(Value::as_u64) else {
                    return;
                };
                let Some(project) = ordered.get(index as usize).cloned() else {
                    return;
                };
                self.open_project(&project, self.default_new_window);
            }
            Err(error) => {
                self.notify_error(&pick_error(&error, self.lang));
            }
        }
    }
}

fn parse_default_new_window(settings: Option<&Value>) -> bool {
    !matches!(
        settings
            .and_then(|settings| settings.get("defaultOpenMode"))
            .and_then(Value::as_str),
        Some("currentWindow")
    )
}

/// `winc/showPick` 的错误说明：宿主对弹窗类请求要求 5 秒内一次性用户操作授权，
/// 超时时给出可操作的重试提示，而不是直接展示宿主的技术性规则文本。
fn pick_error(error: &RpcError, lang: Lang) -> String {
    match error.code {
        -32004 => lang
            .pick(
                "快捷切换响应超时，请再按一次 Ctrl+Alt+P",
                "Quick Switch timed out; press Ctrl+Alt+P again",
            )
            .to_string(),
        -32008 => lang
            .pick(
                "已有选择面板打开，请先关闭后再切换项目",
                "A picker is already open; close it before switching projects",
            )
            .to_string(),
        _ => tr!(
            lang,
            "无法打开项目列表：{message}",
            "Cannot open the project list: {message}",
            message = error.message
        ),
    }
}

fn open_error(error: &RpcError, lang: Lang) -> String {
    match error.code {
        -32004 => lang
            .pick(
                "操作已超时，请在 Winc 中重新操作后再试",
                "The action timed out. Try again in Winc.",
            )
            .to_string(),
        -32006 => lang
            .pick(
                "SSH 主机不可用或尚未连接：若是手工添加的远端项目，请先在 Winc 中打开一次该远端文件夹，再打开此项目",
                "The SSH host is unavailable or not connected yet: for a remote project added by hand, open that remote folder once in Winc first, then try again",
            )
            .to_string(),
        -32007 => lang
            .pick(
                "目标不是可以打开的文件夹",
                "The target is not a folder that can be opened",
            )
            .to_string(),
        -32010 => lang
            .pick(
                "缺少打开该位置的权限",
                "Permission to open this location is missing",
            )
            .to_string(),
        -32602 => lang
            .pick("打开参数无效", "Invalid parameters for opening")
            .to_string(),
        _ => tr!(
            lang,
            "打开失败（{code}）：{message}",
            "Open failed ({code}): {message}",
            code = error.code,
            message = error.message
        ),
    }
}

fn main() {
    let mut app = App::new();
    while let Some(message) = app.rpc.next_message() {
        if message.get("method").and_then(Value::as_str) == Some("winc/exit") {
            break;
        }
        app.dispatch(&message);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_local_remote_and_null_workspace() {
        let local = test_support::local_path("work/demo");
        assert_eq!(Location::from_host(&Value::Null), None);
        assert_eq!(
            Location::from_host(&json!({"path": local, "remote": null})),
            Some(Location::Local { path: local })
        );
        assert_eq!(
            Location::from_host(
                &json!({"path": null, "remote": {"host": "me@build", "path": "/srv/app"}})
            ),
            Some(Location::Remote {
                host: "me@build".to_string(),
                path: "/srv/app".to_string()
            })
        );
        assert_eq!(
            Location::from_host(&json!({"path": "", "remote": null})),
            None
        );
    }

    #[test]
    fn default_open_mode_defaults_to_new_window() {
        assert!(parse_default_new_window(None));
        assert!(parse_default_new_window(Some(&json!({}))));
        assert!(parse_default_new_window(Some(
            &json!({"defaultOpenMode": "newWindow"})
        )));
        assert!(parse_default_new_window(Some(
            &json!({"defaultOpenMode": "weird"})
        )));
        assert!(!parse_default_new_window(Some(
            &json!({"defaultOpenMode": "currentWindow"})
        )));
    }

    fn rpc_error(code: i64, message: &str) -> RpcError {
        RpcError {
            code,
            message: message.to_string(),
        }
    }

    #[test]
    fn maps_open_folder_errors() {
        assert!(open_error(&rpc_error(-32004, "x"), Lang::Zh).contains("超时"));
        assert!(open_error(&rpc_error(-32006, "x"), Lang::Zh).contains("SSH"));
        assert!(open_error(&rpc_error(-32006, "x"), Lang::Zh).contains("先在 Winc 中打开一次"));
        assert!(open_error(&rpc_error(-32007, "x"), Lang::Zh).contains("文件夹"));
        assert!(open_error(&rpc_error(-32010, "x"), Lang::Zh).contains("权限"));
        assert!(open_error(&rpc_error(-1, "boom"), Lang::Zh).contains("boom"));

        assert!(open_error(&rpc_error(-32004, "x"), Lang::En).contains("timed out"));
        assert!(open_error(&rpc_error(-32006, "x"), Lang::En).contains("SSH"));
        assert!(open_error(&rpc_error(-32006, "x"), Lang::En)
            .contains("open that remote folder once in Winc first"));
        assert!(open_error(&rpc_error(-32007, "x"), Lang::En).contains("folder"));
        assert!(open_error(&rpc_error(-32010, "x"), Lang::En).contains("Permission"));
        assert!(open_error(&rpc_error(-1, "boom"), Lang::En).contains("Open failed (-1): boom"));
        assert!(!open_error(&rpc_error(-32004, "x"), Lang::En).contains("超时"));
    }

    #[test]
    fn maps_pick_errors() {
        let timeout = rpc_error(
            -32004,
            "winc/showPick 只在点击插件、运行动作或打开其页面之后的 5 秒内有效，且只能用一次",
        );
        assert!(pick_error(&timeout, Lang::Zh).contains("再按一次 Ctrl+Alt+P"));
        assert!(!pick_error(&timeout, Lang::Zh).contains("5 秒内有效"));
        assert!(pick_error(&timeout, Lang::En).contains("press Ctrl+Alt+P again"));
        assert!(!pick_error(&timeout, Lang::En).contains("5 seconds"));

        let busy = rpc_error(-32008, "busy");
        assert!(pick_error(&busy, Lang::Zh).contains("请先关闭"));
        assert!(pick_error(&busy, Lang::En).contains("close it before"));

        assert!(pick_error(&rpc_error(-1, "boom"), Lang::Zh).contains("无法打开项目列表：boom"));
        assert!(pick_error(&rpc_error(-1, "boom"), Lang::En)
            .contains("Cannot open the project list: boom"));
    }
}
