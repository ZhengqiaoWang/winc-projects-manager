//! 侧边栏页面的节点构造（纯函数，便于测试）。

use crate::model::{group_item_id, group_projects, project_item_id, Location, Project};
use serde_json::{json, Value};

pub const PAGE: &str = "projects";
pub const TREE_ID: &str = "tree.main";
pub const STATUS_ID: &str = "current";

pub const BTN_SAVE: &str = "save_current";
pub const BTN_EDIT: &str = "edit_data";
pub const BTN_RELOAD: &str = "reload";
pub const BTN_OPEN_NEW: &str = "open_new";
pub const BTN_OPEN_CURRENT: &str = "open_current";

pub struct View<'a> {
    pub projects: &'a [Project],
    pub workspace: Option<&'a Location>,
    pub selected: Option<&'a str>,
    pub error: Option<&'a str>,
}

pub fn clip_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

pub fn current_project<'a>(
    projects: &'a [Project],
    workspace: Option<&Location>,
) -> Option<&'a Project> {
    let key = workspace?.key();
    projects
        .iter()
        .find(|project| project.location.key() == key)
}

/// 快速切换列表里一项的说明：分组 · 标签 · 位置。
pub fn switch_detail(project: &Project) -> String {
    let mut parts: Vec<String> = Vec::new();
    parts.push(
        project
            .group
            .clone()
            .unwrap_or_else(|| "未分组".to_string()),
    );
    if !project.tags.is_empty() {
        parts.push(project.tags.join(", "));
    }
    parts.push(project.location.display());
    clip_chars(&parts.join(" · "), 200)
}

fn project_item(project: &Project, current_key: Option<&str>) -> Value {
    let key = project.location.key();
    let is_current = current_key == Some(key.as_str());
    let text = if is_current {
        format!("• {}", project.alias)
    } else {
        project.alias.clone()
    };
    let mut details: Vec<String> = Vec::new();
    if let Location::Remote { host, .. } = &project.location {
        details.push(host.clone());
    }
    if !project.tags.is_empty() {
        details.push(project.tags.join(" · "));
    }
    let icon = if project.location.is_remote() {
        "icons/project-remote.svg"
    } else {
        "icons/project.svg"
    };
    let mut item = json!({
        "id": project_item_id(project),
        "text": text,
        "icon": icon
    });
    if !details.is_empty() {
        item["detail"] = json!(details.join(" · "));
    }
    item
}

fn selection_exists(view: &View<'_>, selected: &str) -> bool {
    if view
        .projects
        .iter()
        .any(|project| project_item_id(project) == selected)
    {
        return true;
    }
    group_projects(view.projects)
        .iter()
        .any(|group| group_item_id(group.name.as_deref()) == selected)
}

pub fn build_nodes(view: &View<'_>) -> Vec<Value> {
    let current = current_project(view.projects, view.workspace);
    let current_key = current.map(|project| project.location.key());
    let mut nodes: Vec<Value> = Vec::new();

    // 顶栏：当前文件夹状态 + 数据文件工具按钮。
    let mut header: Vec<Value> = Vec::new();
    if view.error.is_none() {
        match (view.workspace, current) {
            (None, _) => header.push(json!({
                "type": "text",
                "text": "当前窗口没有打开文件夹",
                "muted": true
            })),
            (Some(_), Some(project)) => header.push(json!({
                "type": "text",
                "text": format!("当前：{}", project.alias)
            })),
            (Some(_), None) => header.push(json!({
                "type": "button",
                "id": BTN_SAVE,
                "text": "＋ 保存当前文件夹为项目",
                "primary": true
            })),
        }
    }
    header.push(json!({
        "type": "box",
        "direction": "row",
        "gap": 6,
        "children": [
            {"type": "button", "id": BTN_EDIT, "text": "编辑 projects.json", "subtle": true},
            {"type": "button", "id": BTN_RELOAD, "text": "刷新", "subtle": true}
        ]
    }));
    nodes.push(json!({"type": "box", "id": "header", "gap": 6, "children": header}));

    if let Some(error) = view.error {
        nodes.push(json!({"type": "separator"}));
        nodes.push(json!({
            "type": "text",
            "text": "projects.json 解析失败",
            "tone": "error"
        }));
        nodes.push(json!({"type": "text", "text": error}));
        nodes.push(json!({
            "type": "text",
            "muted": true,
            "text": "修正文件后点击上方「刷新」。修正前不会写入数据，也不能打开项目。"
        }));
        return nodes;
    }

    if view.projects.is_empty() {
        nodes.push(json!({
            "type": "text",
            "muted": true,
            "text": "还没有保存的项目。打开一个文件夹后，点击上方「保存当前文件夹为项目」；也可以直接编辑 projects.json。"
        }));
    } else {
        let groups = group_projects(view.projects);
        let selected = view
            .selected
            .filter(|selected| selection_exists(view, selected));
        let items: Vec<Value> = groups
            .iter()
            .map(|group| {
                let children: Vec<Value> = group
                    .projects
                    .iter()
                    .map(|project| project_item(project, current_key.as_deref()))
                    .collect();
                json!({
                    "id": group_item_id(group.name.as_deref()),
                    "text": group.name.clone().unwrap_or_else(|| "未分组".to_string()),
                    "detail": group.projects.len().to_string(),
                    "icon": "winc:folder",
                    "expanded": true,
                    "items": children
                })
            })
            .collect();
        nodes.push(json!({
            "type": "tree",
            "id": TREE_ID,
            "selected": selected,
            "items": items
        }));
    }

    if let Some(selected) = view.selected {
        if let Some(project) = view
            .projects
            .iter()
            .find(|project| project_item_id(project) == selected)
        {
            let group = project
                .group
                .clone()
                .unwrap_or_else(|| "未分组".to_string());
            let tags = if project.tags.is_empty() {
                "无".to_string()
            } else {
                project.tags.join("、")
            };
            nodes.push(json!({
                "type": "box",
                "id": "detail",
                "style": "card",
                "gap": 6,
                "children": [
                    {"type": "text", "text": project.alias},
                    {"type": "text", "text": format!("位置：{}", project.location.display()), "muted": true},
                    {"type": "text", "text": format!("分组：{group} · 标签：{tags}")},
                    {"type": "text", "text": "别名、分组和标签可在 projects.json 中直接修改。", "muted": true},
                    {
                        "type": "box",
                        "direction": "row",
                        "gap": 6,
                        "children": [
                            {"type": "button", "id": BTN_OPEN_NEW, "text": "新窗口打开", "primary": true},
                            {"type": "button", "id": BTN_OPEN_CURRENT, "text": "当前窗口打开"}
                        ]
                    }
                ]
            }));
        }
    }

    nodes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Doc;
    use serde_json::Map;

    fn fixture() -> Doc {
        Doc::parse(
            r#"{
                "projects": [
                    {"alias": "本地项目", "group": "工作", "tags": ["c++", "客户端"], "path": "C:/work/local"},
                    {"alias": "远端项目", "remote": {"host": "me@build", "path": "/srv/remote"}}
                ]
            }"#,
        )
        .expect("parse")
    }

    fn find_node<'a>(nodes: &'a [Value], id: &str) -> Option<&'a Value> {
        fn walk<'a>(value: &'a Value, id: &str) -> Option<&'a Value> {
            if value.get("id").and_then(Value::as_str) == Some(id) {
                return Some(value);
            }
            for key in ["children", "items"] {
                if let Some(list) = value.get(key).and_then(Value::as_array) {
                    for child in list {
                        if let Some(found) = walk(child, id) {
                            return Some(found);
                        }
                    }
                }
            }
            None
        }
        nodes.iter().find_map(|node| walk(node, id))
    }

    #[test]
    fn renders_header_tree_and_empty_detail() {
        let doc = fixture();
        let workspace = Location::Local {
            path: "C:/work/local".into(),
        };
        let nodes = build_nodes(&View {
            projects: &doc.projects,
            workspace: Some(&workspace),
            selected: None,
            error: None,
        });
        let header = find_node(&nodes, "header").expect("header");
        let header_text = header["children"][0]["text"].as_str().unwrap();
        assert_eq!(header_text, "当前：本地项目");
        assert!(find_node(&nodes, BTN_SAVE).is_none());
        assert!(find_node(&nodes, "detail").is_none());

        let tree = find_node(&nodes, TREE_ID).expect("tree");
        assert_eq!(tree["items"].as_array().unwrap().len(), 2);
        let groups = tree["items"].as_array().unwrap();
        assert_eq!(groups[0]["text"], "工作");
        assert_eq!(groups[0]["items"][0]["text"], "• 本地项目");
        assert_eq!(groups[0]["items"][0]["detail"], "c++ · 客户端");
        assert_eq!(groups[1]["text"], "未分组");
        assert_eq!(groups[1]["items"][0]["text"], "远端项目");
        assert_eq!(groups[1]["items"][0]["detail"], "me@build");
        assert_eq!(groups[1]["items"][0]["icon"], "icons/project-remote.svg");
    }

    #[test]
    fn save_button_when_workspace_not_saved() {
        let doc = fixture();
        let workspace = Location::Local {
            path: "C:/work/other".into(),
        };
        let nodes = build_nodes(&View {
            projects: &doc.projects,
            workspace: Some(&workspace),
            selected: None,
            error: None,
        });
        assert!(find_node(&nodes, BTN_SAVE).is_some());
    }

    #[test]
    fn no_folder_message() {
        let doc = fixture();
        let nodes = build_nodes(&View {
            projects: &doc.projects,
            workspace: None,
            selected: None,
            error: None,
        });
        let header = find_node(&nodes, "header").unwrap();
        assert_eq!(header["children"][0]["text"], "当前窗口没有打开文件夹");
        assert!(find_node(&nodes, BTN_SAVE).is_none());
    }

    #[test]
    fn selected_project_shows_detail_card() {
        let doc = fixture();
        let id = project_item_id(&doc.projects[0]);
        let nodes = build_nodes(&View {
            projects: &doc.projects,
            workspace: None,
            selected: Some(&id),
            error: None,
        });
        let detail = find_node(&nodes, "detail").expect("detail card");
        let json = serde_json::to_string(detail).unwrap();
        assert!(json.contains("本地项目"));
        assert!(json.contains("分组：工作 · 标签：c++、客户端"));
        assert!(json.contains("C:/work/local"));
        assert!(json.contains(BTN_OPEN_NEW));
        assert!(json.contains(BTN_OPEN_CURRENT));
        let tree = find_node(&nodes, TREE_ID).unwrap();
        assert_eq!(tree["selected"], id);
    }

    #[test]
    fn selected_group_hides_detail_card() {
        let doc = fixture();
        let group_id = group_item_id(Some("工作"));
        let nodes = build_nodes(&View {
            projects: &doc.projects,
            workspace: None,
            selected: Some(&group_id),
            error: None,
        });
        assert!(find_node(&nodes, "detail").is_none());
        assert_eq!(find_node(&nodes, TREE_ID).unwrap()["selected"], group_id);
    }

    #[test]
    fn stale_selection_is_sent_as_null() {
        let doc = fixture();
        let nodes = build_nodes(&View {
            projects: &doc.projects,
            workspace: None,
            selected: Some("p:gone"),
            error: None,
        });
        let tree = find_node(&nodes, TREE_ID).unwrap();
        assert!(tree["selected"].is_null());
    }

    #[test]
    fn empty_projects_shows_hint() {
        let nodes = build_nodes(&View {
            projects: &[],
            workspace: None,
            selected: None,
            error: None,
        });
        assert!(find_node(&nodes, TREE_ID).is_none());
        let json = serde_json::to_string(&nodes).unwrap();
        assert!(json.contains("还没有保存的项目"));
    }

    #[test]
    fn error_state_hides_tree_and_save_button() {
        let doc = fixture();
        let workspace = Location::Local {
            path: "C:/work/other".into(),
        };
        let nodes = build_nodes(&View {
            projects: &doc.projects,
            workspace: Some(&workspace),
            selected: None,
            error: Some("JSON 语法错误：line 1"),
        });
        assert!(find_node(&nodes, TREE_ID).is_none());
        assert!(find_node(&nodes, BTN_SAVE).is_none());
        assert!(find_node(&nodes, BTN_EDIT).is_some());
        assert!(find_node(&nodes, BTN_RELOAD).is_some());
        let json = serde_json::to_string(&nodes).unwrap();
        assert!(json.contains("projects.json 解析失败"));
        assert!(json.contains("JSON 语法错误：line 1"));
    }

    #[test]
    fn theme_uses_no_hardcoded_colors_and_clips_text() {
        let doc = fixture();
        let nodes = build_nodes(&View {
            projects: &doc.projects,
            workspace: None,
            selected: None,
            error: None,
        });
        let json = serde_json::to_string(&nodes).unwrap();
        assert!(!json.contains("#"));
        assert!(clip_chars("一二三四五", 3) == "一二…");
        assert_eq!(clip_chars("abc", 3), "abc");
    }

    #[test]
    fn build_project_with_extra_still_works() {
        let project = Project {
            alias: "x".into(),
            group: None,
            tags: vec![],
            location: Location::Local {
                path: "C:/x".into(),
            },
            extra: Map::new(),
        };
        assert!(switch_detail(&project).contains("未分组"));
        assert!(switch_detail(&project).contains("C:/x"));
    }
}
