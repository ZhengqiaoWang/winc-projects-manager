//! 侧边栏页面的节点构造（纯函数，便于测试）。

use crate::i18n::{tr, Lang};
use crate::model::{
    group_item_id, group_projects, project_item_id, recent_item_id, Location, Project,
};
use crate::recent::RecentProject;
use serde_json::{json, Value};

pub const PAGE: &str = "projects";
pub const TREE_ID: &str = "tree.main";
pub const RECENT_TREE_ID: &str = "tree.recent";
pub const BTN_TOGGLE_RECENT: &str = "toggle_recent";
pub const LIST_ID: &str = "lists";
pub const FILTER_ID: &str = "filter";
pub const STATUS_ID: &str = "current";

pub const BTN_SAVE: &str = "save_current";
pub const BTN_EDIT: &str = "edit_data";
pub const BTN_RELOAD: &str = "reload";
pub const BTN_OPEN_NEW: &str = "open_new";
pub const BTN_OPEN_CURRENT: &str = "open_current";

pub struct View<'a> {
    pub projects: &'a [Project],
    pub recent: &'a [RecentProject],
    pub filter: &'a str,
    pub recent_collapsed: bool,
    pub workspace: Option<&'a Location>,
    pub selected: Option<&'a str>,
    pub error: Option<&'a str>,
    pub lang: Lang,
}

fn contains_ci(haystack: &str, needle: &str) -> bool {
    haystack.to_lowercase().contains(needle)
}

/// 别名、分组、标签与位置任一包含关键词即命中（忽略大小写）。
pub fn matches_project(project: &Project, keyword: &str) -> bool {
    if keyword.is_empty() {
        return true;
    }
    let needle = keyword.to_lowercase();
    contains_ci(&project.alias, &needle)
        || project
            .group
            .as_deref()
            .is_some_and(|group| contains_ci(group, &needle))
        || project.tags.iter().any(|tag| contains_ci(tag, &needle))
        || contains_ci(&project.location.display(), &needle)
}

pub fn matches_recent(recent: &RecentProject, keyword: &str) -> bool {
    if keyword.is_empty() {
        return true;
    }
    let needle = keyword.to_lowercase();
    contains_ci(&recent.name, &needle) || contains_ci(&recent.location.display(), &needle)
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
pub fn switch_detail(project: &Project, lang: Lang) -> String {
    let mut parts: Vec<String> = Vec::new();
    parts.push(
        project
            .group
            .clone()
            .unwrap_or_else(|| lang.pick("未分组", "Ungrouped").to_string()),
    );
    if !project.tags.is_empty() {
        parts.push(project.tags.join(", "));
    }
    parts.push(project.location.display());
    clip_chars(&parts.join(" · "), 200)
}

fn edit_tip(lang: Lang) -> &'static str {
    lang.pick(
        "别名、分组和标签可在 projects.json 中直接修改。",
        "Edit projects.json directly to change the alias, group and tags.",
    )
}

fn recent_tip(lang: Lang) -> &'static str {
    lang.pick(
        "来自 Winc 最近项目，不会自动写入 projects.json。",
        "From recent projects in Winc; not added to projects.json automatically.",
    )
}

fn project_item(project: &Project, current_key: Option<&str>, lang: Lang) -> Value {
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
        "icon": icon,
        "tooltip": edit_tip(lang)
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
    if view
        .recent
        .iter()
        .any(|recent| recent_item_id(&recent.location) == selected)
    {
        return true;
    }
    group_projects(view.projects)
        .iter()
        .any(|group| group_item_id(group.name.as_deref()) == selected)
}

fn is_saved_project_selection(view: &View<'_>, selected: &str) -> bool {
    view.projects
        .iter()
        .any(|project| project_item_id(project) == selected)
        || group_projects(view.projects)
            .iter()
            .any(|group| group_item_id(group.name.as_deref()) == selected)
}

fn recent_status(recent: &RecentProject, saved: bool, current: bool, lang: Lang) -> String {
    let mut parts: Vec<String> = Vec::new();
    if current {
        parts.push(
            lang.pick("当前窗口打开中", "Open in this window")
                .to_string(),
        );
    } else if recent.window.is_some() {
        parts.push(
            lang.pick("其他窗口打开中", "Open in another window")
                .to_string(),
        );
    }
    if recent.pinned {
        parts.push(lang.pick("已固定", "Pinned").to_string());
    }
    parts.push(
        lang.pick(
            if saved { "已保存" } else { "未保存" },
            if saved { "Saved" } else { "Not saved" },
        )
        .to_string(),
    );
    parts.join(" · ")
}

fn open_buttons(lang: Lang) -> Value {
    json!({
        "type": "box",
        "direction": "row",
        "gap": 6,
        "children": [
            {
                "type": "button",
                "id": BTN_OPEN_NEW,
                "text": lang.pick("新窗口打开", "Open in New Window"),
                "primary": true
            },
            {
                "type": "button",
                "id": BTN_OPEN_CURRENT,
                "text": lang.pick("当前窗口打开", "Open in Current Window")
            }
        ]
    })
}

fn detail_card(lang: Lang, children: Vec<Value>) -> Value {
    let mut all = children;
    all.push(open_buttons(lang));
    json!({
        "type": "box",
        "id": "detail",
        "style": "card",
        "gap": 6,
        "children": all
    })
}

pub fn build_nodes(view: &View<'_>) -> Vec<Value> {
    let lang = view.lang;
    let current = current_project(view.projects, view.workspace);
    let current_key = current.map(|project| project.location.key());
    let mut nodes: Vec<Value> = Vec::new();

    // 顶栏：当前文件夹状态 + 数据文件工具按钮。
    let mut header: Vec<Value> = Vec::new();
    if view.error.is_none() {
        match (view.workspace, current) {
            (None, _) => header.push(json!({
                "type": "text",
                "text": lang.pick(
                    "当前窗口没有打开文件夹",
                    "No folder is open in this window"
                ),
                "muted": true
            })),
            (Some(_), Some(project)) => header.push(json!({
                "type": "text",
                "text": tr!(
                    lang,
                    "当前：{alias}",
                    "Current: {alias}",
                    alias = project.alias
                )
            })),
            (Some(_), None) => header.push(json!({
                "type": "button",
                "id": BTN_SAVE,
                "text": lang.pick(
                    "＋ 保存当前文件夹为项目",
                    "+ Save Current Folder as Project"
                ),
                "primary": true
            })),
        }
    }
    header.push(json!({
        "type": "box",
        "direction": "row",
        "gap": 6,
        "children": [
            {
                "type": "button",
                "id": BTN_EDIT,
                "text": lang.pick("编辑 projects.json", "Edit projects.json"),
                "tooltip": edit_tip(lang),
                "subtle": true
            },
            {
                "type": "button",
                "id": BTN_RELOAD,
                "text": lang.pick("刷新", "Refresh"),
                "subtle": true
            }
        ]
    }));
    nodes.push(json!({"type": "box", "id": "header", "gap": 6, "children": header}));

    if let Some(error) = view.error {
        nodes.push(json!({"type": "separator"}));
        nodes.push(json!({
            "type": "text",
            "text": lang.pick(
                "projects.json 解析失败",
                "Failed to parse projects.json"
            ),
            "tone": "error"
        }));
        nodes.push(json!({"type": "text", "text": error}));
        nodes.push(json!({
            "type": "text",
            "muted": true,
            "text": lang.pick(
                "修正文件后点击上方「刷新」。修正前不会写入数据，也不能打开项目。",
                "Fix the file and click Refresh above. Until then nothing is written and no project can be opened."
            )
        }));
        return nodes;
    }

    let keyword = view.filter.trim();
    nodes.push(json!({
        "type": "input",
        "id": FILTER_ID,
        "value": view.filter,
        "placeholder": lang.pick(
            "搜索项目（别名、分组、标签、路径）",
            "Filter projects (alias, group, tag, path)"
        )
    }));

    let filtered: Vec<Project> = view
        .projects
        .iter()
        .filter(|project| matches_project(project, keyword))
        .cloned()
        .collect();
    let filtered_recent: Vec<RecentProject> = view
        .recent
        .iter()
        .filter(|recent| matches_recent(recent, keyword))
        .cloned()
        .collect();
    let filtered_view = View {
        projects: &filtered,
        recent: &filtered_recent,
        ..*view
    };
    let selected = view
        .selected
        .filter(|selected| selection_exists(&filtered_view, selected));

    // 项目信息固定在列表上方：无论列表多长，都不必滚到底部查看信息或选择打开方式。
    if let Some(selected) = selected {
        if let Some(project) = filtered
            .iter()
            .find(|project| project_item_id(project) == selected)
        {
            let group = project
                .group
                .clone()
                .unwrap_or_else(|| lang.pick("未分组", "Ungrouped").to_string());
            let tags = if project.tags.is_empty() {
                lang.pick("无", "None").to_string()
            } else if lang == Lang::Zh {
                project.tags.join("、")
            } else {
                project.tags.join(", ")
            };
            let location = project.location.display();
            nodes.push(detail_card(
                lang,
                vec![
                    json!({"type": "text", "text": project.alias}),
                    json!({
                        "type": "text",
                        "text": tr!(lang, "位置：{location}", "Location: {location}", location = location),
                        "muted": true
                    }),
                    json!({
                        "type": "text",
                        "text": tr!(
                            lang,
                            "分组：{group} · 标签：{tags}",
                            "Group: {group} · Tags: {tags}",
                            group = group,
                            tags = tags
                        )
                    }),
                ],
            ));
        } else if let Some(recent) = filtered_recent
            .iter()
            .find(|recent| recent_item_id(&recent.location) == selected)
        {
            let saved = view
                .projects
                .iter()
                .any(|project| project.location.key() == recent.location.key());
            let is_current = current_key.as_deref() == Some(recent.location.key().as_str());
            let location = recent.location.display();
            let status = recent_status(recent, saved, is_current, lang);
            nodes.push(detail_card(
                lang,
                vec![
                    json!({"type": "text", "text": recent.name}),
                    json!({
                        "type": "text",
                        "text": tr!(lang, "位置：{location}", "Location: {location}", location = location),
                        "muted": true
                    }),
                    json!({
                        "type": "text",
                        "text": tr!(lang, "状态：{status}", "Status: {status}", status = status)
                    }),
                ],
            ));
        }
    }

    let saved_selected = selected.filter(|selected| is_saved_project_selection(view, selected));
    let recent_selected = selected.filter(|selected| {
        filtered_recent
            .iter()
            .any(|recent| recent_item_id(&recent.location) == *selected)
    });

    let mut list_nodes: Vec<Value> = Vec::new();
    if filtered.is_empty() {
        list_nodes.push(json!({
            "type": "text",
            "muted": true,
            "text": if keyword.is_empty() {
                lang.pick(
                    "还没有保存的项目。打开一个文件夹后，点击上方「保存当前文件夹为项目」；也可以直接编辑 projects.json。",
                    "No saved projects yet. Open a folder and click Save Current Folder as Project above, or edit projects.json directly."
                )
            } else {
                lang.pick("没有匹配的项目", "No matching projects")
            }
        }));
    } else {
        let groups = group_projects(&filtered);
        let items: Vec<Value> = groups
            .iter()
            .map(|group| {
                let children: Vec<Value> = group
                    .projects
                    .iter()
                    .map(|project| project_item(project, current_key.as_deref(), lang))
                    .collect();
                json!({
                    "id": group_item_id(group.name.as_deref()),
                    "text": group
                        .name
                        .clone()
                        .unwrap_or_else(|| lang.pick("未分组", "Ungrouped").to_string()),
                    "detail": group.projects.len().to_string(),
                    "icon": "winc:folder",
                    "expanded": true,
                    "items": children
                })
            })
            .collect();
        list_nodes.push(json!({
            "type": "tree",
            "id": TREE_ID,
            "selected": saved_selected,
            "items": items
        }));
    }

    let recent_items: Vec<Value> = filtered_recent
        .iter()
        .map(|recent| {
            let is_current = current_key.as_deref() == Some(recent.location.key().as_str());
            let saved = view
                .projects
                .iter()
                .any(|project| project.location.key() == recent.location.key());
            let text = if is_current {
                format!("• {}", recent.name)
            } else if recent.pinned {
                format!("★ {}", recent.name)
            } else {
                recent.name.clone()
            };
            let icon = if recent.location.is_remote() {
                "icons/project-remote.svg"
            } else {
                "icons/project.svg"
            };
            json!({
                "id": recent_item_id(&recent.location),
                "text": text,
                "detail": format!("{} · {}", recent.location.display(), recent_status(recent, saved, is_current, lang)),
                "icon": icon,
                "tooltip": recent_tip(lang)
            })
        })
        .collect();
    if !recent_items.is_empty() {
        list_nodes.push(json!({"type": "separator"}));
        let arrow = if view.recent_collapsed { "▸" } else { "▾" };
        list_nodes.push(json!({
            "type": "button",
            "id": BTN_TOGGLE_RECENT,
            "text": tr!(
                lang,
                "{arrow} Winc 最近项目（{count}）",
                "{arrow} Recent in Winc ({count})",
                arrow = arrow,
                count = recent_items.len()
            ),
            "subtle": true
        }));
        if !view.recent_collapsed {
            list_nodes.push(json!({
                "type": "tree",
                "id": RECENT_TREE_ID,
                "selected": recent_selected,
                "items": recent_items
            }));
        }
    }

    nodes.push(json!({
        "type": "box",
        "id": LIST_ID,
        "grow": true,
        "gap": 6,
        "children": list_nodes
    }));

    nodes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Doc;
    use crate::test_support;
    use serde_json::Map;

    fn fixture() -> Doc {
        Doc::parse(
            &format!(
                r#"{{
                "projects": [
                    {{"alias": "本地项目", "group": "工作", "tags": ["c++", "客户端"], "path": {}}},
                    {{"alias": "远端项目", "remote": {{"host": "me@build", "path": "/srv/remote"}}}}
                ]
            }}"#,
                test_support::local_path_json("work/local")
            ),
            Lang::Zh,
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
            path: test_support::local_path("work/local"),
        };
        let nodes = build_nodes(&View {
            recent: &[],
            filter: "",
            recent_collapsed: false,
            projects: &doc.projects,
            workspace: Some(&workspace),
            selected: None,
            error: None,
            lang: Lang::Zh,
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
            path: test_support::local_path("work/other"),
        };
        let nodes = build_nodes(&View {
            recent: &[],
            filter: "",
            recent_collapsed: false,
            projects: &doc.projects,
            workspace: Some(&workspace),
            selected: None,
            error: None,
            lang: Lang::Zh,
        });
        assert!(find_node(&nodes, BTN_SAVE).is_some());
    }

    #[test]
    fn no_folder_message() {
        let doc = fixture();
        let nodes = build_nodes(&View {
            recent: &[],
            filter: "",
            recent_collapsed: false,
            projects: &doc.projects,
            workspace: None,
            selected: None,
            error: None,
            lang: Lang::Zh,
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
            recent: &[],
            filter: "",
            recent_collapsed: false,
            projects: &doc.projects,
            workspace: None,
            selected: Some(&id),
            error: None,
            lang: Lang::Zh,
        });
        let detail = find_node(&nodes, "detail").expect("detail card");
        let json = serde_json::to_string(detail).unwrap();
        assert!(json.contains("本地项目"));
        assert!(json.contains("分组：工作 · 标签：c++、客户端"));
        assert!(json.contains(&test_support::local_path("work/local")));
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
            recent: &[],
            filter: "",
            recent_collapsed: false,
            projects: &doc.projects,
            workspace: None,
            selected: Some(&group_id),
            error: None,
            lang: Lang::Zh,
        });
        assert!(find_node(&nodes, "detail").is_none());
        assert_eq!(find_node(&nodes, TREE_ID).unwrap()["selected"], group_id);
    }

    #[test]
    fn stale_selection_is_sent_as_null() {
        let doc = fixture();
        let nodes = build_nodes(&View {
            recent: &[],
            filter: "",
            recent_collapsed: false,
            projects: &doc.projects,
            workspace: None,
            selected: Some("p:gone"),
            error: None,
            lang: Lang::Zh,
        });
        let tree = find_node(&nodes, TREE_ID).unwrap();
        assert!(tree["selected"].is_null());
    }

    #[test]
    fn empty_projects_shows_hint() {
        let nodes = build_nodes(&View {
            recent: &[],
            filter: "",
            recent_collapsed: false,
            projects: &[],
            workspace: None,
            selected: None,
            error: None,
            lang: Lang::Zh,
        });
        assert!(find_node(&nodes, TREE_ID).is_none());
        let json = serde_json::to_string(&nodes).unwrap();
        assert!(json.contains("还没有保存的项目"));
    }

    #[test]
    fn error_state_hides_tree_and_save_button() {
        let doc = fixture();
        let workspace = Location::Local {
            path: test_support::local_path("work/other"),
        };
        let nodes = build_nodes(&View {
            recent: &[],
            filter: "",
            recent_collapsed: false,
            projects: &doc.projects,
            workspace: Some(&workspace),
            selected: None,
            error: Some("JSON 语法错误：line 1"),
            lang: Lang::Zh,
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
            recent: &[],
            filter: "",
            recent_collapsed: false,
            projects: &doc.projects,
            workspace: None,
            selected: None,
            error: None,
            lang: Lang::Zh,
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
                path: test_support::local_path("x"),
            },
            extra: Map::new(),
        };
        assert!(switch_detail(&project, Lang::Zh).contains("未分组"));
        assert!(switch_detail(&project, Lang::Zh).contains(&test_support::local_path("x")));
    }

    #[test]
    fn renders_english_when_locale_is_english() {
        let doc = fixture();
        let id = project_item_id(&doc.projects[0]);

        let nodes = build_nodes(&View {
            recent: &[],
            filter: "",
            recent_collapsed: false,
            projects: &doc.projects,
            workspace: Some(&Location::Local {
                path: test_support::local_path("work/other"),
            }),
            selected: Some(&id),
            error: None,
            lang: Lang::En,
        });
        let json = serde_json::to_string(&nodes).unwrap();
        assert!(json.contains("+ Save Current Folder as Project"), "{json}");
        assert!(json.contains("Edit projects.json"), "{json}");
        assert!(json.contains("Refresh"), "{json}");
        assert!(json.contains("Ungrouped"), "{json}");
        assert!(json.contains("Open in New Window"), "{json}");
        assert!(json.contains("Open in Current Window"), "{json}");
        assert!(
            json.contains(&format!(
                "Location: {}",
                test_support::local_path("work/local")
            )),
            "{json}"
        );
        assert!(json.contains("Group: 工作 · Tags: c++"), "{json}");
        assert_eq!(
            find_node(&nodes, BTN_EDIT).unwrap()["tooltip"],
            edit_tip(Lang::En)
        );
        assert!(!serde_json::to_string(find_node(&nodes, "detail").unwrap())
            .unwrap()
            .contains("Edit projects.json directly"));
        assert!(!json.contains("未分组"), "{json}");

        let nodes = build_nodes(&View {
            recent: &[],
            filter: "",
            recent_collapsed: false,
            projects: &doc.projects,
            workspace: None,
            selected: None,
            error: None,
            lang: Lang::En,
        });
        let json = serde_json::to_string(&nodes).unwrap();
        assert!(json.contains("No folder is open in this window"), "{json}");

        let nodes = build_nodes(&View {
            recent: &[],
            filter: "",
            recent_collapsed: false,
            projects: &doc.projects,
            workspace: None,
            selected: None,
            error: Some("broken"),
            lang: Lang::En,
        });
        let json = serde_json::to_string(&nodes).unwrap();
        assert!(json.contains("Failed to parse projects.json"), "{json}");
        assert!(
            json.contains("Fix the file and click Refresh above"),
            "{json}"
        );

        let nodes = build_nodes(&View {
            recent: &[],
            filter: "",
            recent_collapsed: false,
            projects: &[],
            workspace: None,
            selected: None,
            error: None,
            lang: Lang::En,
        });
        let json = serde_json::to_string(&nodes).unwrap();
        assert!(json.contains("No saved projects yet"), "{json}");
        assert!(json.contains("Save Current Folder as Project"), "{json}");
    }

    fn recent_fixture() -> Vec<RecentProject> {
        vec![
            RecentProject {
                location: Location::Local {
                    path: test_support::local_path("work/local"),
                },
                name: "Demo".into(),
                pinned: true,
                opened_at: Some(1700000000),
                window: Some(2),
            },
            RecentProject {
                location: Location::Remote {
                    host: "me@build".into(),
                    path: "/srv/app".into(),
                },
                name: "Server".into(),
                pinned: false,
                opened_at: None,
                window: None,
            },
        ]
    }

    #[test]
    fn renders_filter_input_and_filters_by_alias_group_tag_path() {
        let doc = fixture();
        let recent = recent_fixture();
        let nodes_for = |filter: &str| {
            build_nodes(&View {
                projects: &doc.projects,
                recent: &recent,
                filter,
                recent_collapsed: false,
                workspace: None,
                selected: None,
                error: None,
                lang: Lang::Zh,
            })
        };

        let nodes = nodes_for("c++");
        let input = find_node(&nodes, FILTER_ID).expect("filter input");
        assert_eq!(input["value"], "c++");
        let tree = find_node(&nodes, TREE_ID).expect("tree");
        let groups = tree["items"].as_array().unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0]["text"], "工作");
        assert_eq!(groups[0]["items"][0]["text"], "本地项目");
        assert!(find_node(&nodes, RECENT_TREE_ID).is_none());

        let host = nodes_for("me@build");
        let tree = find_node(&host, TREE_ID).unwrap();
        assert_eq!(
            tree["items"].as_array().unwrap()[0]["items"][0]["text"],
            "远端项目"
        );
        let upper = nodes_for("WORK/LOCAL");
        let tree = find_node(&upper, TREE_ID).unwrap();
        assert_eq!(
            tree["items"].as_array().unwrap()[0]["items"][0]["text"],
            "本地项目"
        );
        let group = nodes_for("工作");
        let tree = find_node(&group, TREE_ID).unwrap();
        assert_eq!(tree["items"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn empty_filter_result_hides_tree_and_detail() {
        let doc = fixture();
        let id = project_item_id(&doc.projects[0]);
        let recent = recent_fixture();
        let nodes = build_nodes(&View {
            projects: &doc.projects,
            recent: &recent,
            filter: "no-such-project",
            recent_collapsed: false,
            workspace: None,
            selected: Some(&id),
            error: None,
            lang: Lang::En,
        });
        assert!(find_node(&nodes, TREE_ID).is_none());
        assert!(find_node(&nodes, RECENT_TREE_ID).is_none());
        assert!(find_node(&nodes, "detail").is_none());
        assert!(serde_json::to_string(&nodes)
            .unwrap()
            .contains("No matching projects"));
        assert!(serde_json::to_string(&nodes)
            .unwrap()
            .contains("Filter projects"));
    }

    #[test]
    fn renders_recent_section_with_status_marks_and_filter() {
        let doc = fixture();
        let recent = recent_fixture();
        let workspace = Location::Local {
            path: test_support::local_path("work/local"),
        };
        let nodes = build_nodes(&View {
            projects: &doc.projects,
            recent: &recent,
            filter: "",
            recent_collapsed: false,
            workspace: Some(&workspace),
            selected: None,
            error: None,
            lang: Lang::Zh,
        });
        let tree = find_node(&nodes, RECENT_TREE_ID).expect("recent tree");
        let items = tree["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["id"], recent_item_id(&recent[0].location));
        assert_eq!(items[0]["text"], "• Demo");
        assert!(items[0]["detail"].as_str().unwrap().contains("已保存"));
        assert_eq!(items[1]["text"], "Server");
        assert!(items[1]["detail"].as_str().unwrap().contains("未保存"));
        assert_eq!(items[1]["icon"], "icons/project-remote.svg");

        let nodes = build_nodes(&View {
            projects: &doc.projects,
            recent: &recent,
            filter: "me@build",
            recent_collapsed: false,
            workspace: None,
            selected: None,
            error: None,
            lang: Lang::En,
        });
        let tree = find_node(&nodes, RECENT_TREE_ID).expect("recent tree");
        assert_eq!(tree["items"].as_array().unwrap().len(), 1);
        assert_eq!(tree["items"][0]["text"], "Server");
        let en = serde_json::to_string(&nodes).unwrap();
        assert!(en.contains("Recent in Winc"), "{en}");
        assert!(en.contains("Not saved"), "{en}");
    }

    #[test]
    fn recent_section_can_collapse() {
        let doc = fixture();
        let recent = recent_fixture();
        let base = View {
            projects: &doc.projects,
            recent: &recent,
            filter: "",
            recent_collapsed: false,
            workspace: None,
            selected: None,
            error: None,
            lang: Lang::Zh,
        };
        let open = build_nodes(&base);
        assert_eq!(
            find_node(&open, BTN_TOGGLE_RECENT).unwrap()["text"],
            "▾ Winc 最近项目（2）"
        );
        assert!(find_node(&open, RECENT_TREE_ID).is_some());

        let closed = build_nodes(&View {
            recent_collapsed: true,
            ..base
        });
        assert_eq!(
            find_node(&closed, BTN_TOGGLE_RECENT).unwrap()["text"],
            "▸ Winc 最近项目（2）"
        );
        assert!(find_node(&closed, RECENT_TREE_ID).is_none());

        let en = build_nodes(&View {
            recent_collapsed: true,
            lang: Lang::En,
            ..base
        });
        assert_eq!(
            find_node(&en, BTN_TOGGLE_RECENT).unwrap()["text"],
            "▸ Recent in Winc (2)"
        );
    }

    #[test]
    fn detail_card_is_fixed_above_scrolling_lists() {
        let doc = fixture();
        let recent = recent_fixture();
        let id = project_item_id(&doc.projects[0]);
        let nodes = build_nodes(&View {
            projects: &doc.projects,
            recent: &recent,
            filter: "",
            recent_collapsed: false,
            workspace: None,
            selected: Some(&id),
            error: None,
            lang: Lang::Zh,
        });
        let ids: Vec<&str> = nodes
            .iter()
            .filter_map(|node| node["id"].as_str())
            .collect();
        assert_eq!(ids, vec!["header", FILTER_ID, "detail", LIST_ID], "{ids:?}");
        assert_eq!(nodes[3]["grow"], true);
        assert!(find_node(
            std::slice::from_ref(find_node(&nodes, LIST_ID).unwrap()),
            "detail"
        )
        .is_none());
        assert!(find_node(&nodes, TREE_ID).is_some());
        assert!(find_node(&nodes, RECENT_TREE_ID).is_some());
    }

    #[test]
    fn selected_recent_shows_detail_card_with_open_buttons() {
        let doc = fixture();
        let recent = recent_fixture();
        let id = recent_item_id(&recent[1].location);
        let nodes = build_nodes(&View {
            projects: &doc.projects,
            recent: &recent,
            filter: "",
            recent_collapsed: false,
            workspace: None,
            selected: Some(&id),
            error: None,
            lang: Lang::Zh,
        });
        let detail = find_node(&nodes, "detail").expect("detail card");
        let text = serde_json::to_string(detail).unwrap();
        assert!(text.contains("Server"), "{text}");
        assert!(text.contains("/srv/app"), "{text}");
        assert!(text.contains("状态：未保存"), "{text}");
        assert!(!text.contains("不会自动写入 projects.json"), "{text}");
        assert!(text.contains(BTN_OPEN_NEW) && text.contains(BTN_OPEN_CURRENT));
        let recent_tree = find_node(&nodes, RECENT_TREE_ID).unwrap();
        assert_eq!(recent_tree["selected"], id);
        let recent_item = recent_tree["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == id)
            .unwrap();
        assert_eq!(recent_item["tooltip"], recent_tip(Lang::Zh));
        assert!(find_node(&nodes, TREE_ID).unwrap()["selected"].is_null());

        let nodes = build_nodes(&View {
            projects: &doc.projects,
            recent: &recent,
            filter: "",
            recent_collapsed: false,
            workspace: None,
            selected: Some(&id),
            error: None,
            lang: Lang::En,
        });
        let text = serde_json::to_string(find_node(&nodes, "detail").unwrap()).unwrap();
        assert!(text.contains("Status: Not saved"), "{text}");
        assert!(
            !text.contains("not added to projects.json automatically"),
            "{text}"
        );
        let recent_tree = find_node(&nodes, RECENT_TREE_ID).unwrap();
        let recent_item = recent_tree["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == id)
            .unwrap();
        assert_eq!(recent_item["tooltip"], recent_tip(Lang::En));
    }

    #[test]
    fn filter_input_is_hidden_in_error_state() {
        let nodes = build_nodes(&View {
            projects: &[],
            recent: &[],
            filter: "x",
            recent_collapsed: false,
            workspace: None,
            selected: None,
            error: Some("broken"),
            lang: Lang::Zh,
        });
        assert!(find_node(&nodes, FILTER_ID).is_none());
    }
}
