//! 数据模型：projects.json 的解析、归一化与序列化。
//!
//! 为了便于用户直接编辑，解析时尽量宽容（缺省字段、tags 可写成字符串、
//! remote 可写成主机字符串、未知字段原样保留），写回时输出规范格式。

use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::path::Path;

pub const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    Local { path: String },
    Remote { host: String, path: String },
}

impl Location {
    /// 用于去重、匹配当前工作区和生成稳定 tree 项 id 的键。
    pub fn key(&self) -> String {
        match self {
            Location::Local { path } => format!("local:{}", normalize_local(path)),
            Location::Remote { host, path } => format!("remote:{host}:{path}"),
        }
    }

    pub fn display(&self) -> String {
        match self {
            Location::Local { path } => path.clone(),
            Location::Remote { host, path } => format!("{host}:{path}"),
        }
    }

    pub fn is_remote(&self) -> bool {
        matches!(self, Location::Remote { .. })
    }

    /// 路径最后一段；根目录等没有名字时退回主机名或原路径。
    pub fn default_alias(&self) -> String {
        let (path, fallback) = match self {
            Location::Local { path } => (path.as_str(), path.as_str()),
            Location::Remote { host, path } => (path.as_str(), host.as_str()),
        };
        let trimmed = path.trim_end_matches(['/', '\\']);
        let name = trimmed.rsplit(['/', '\\']).next().unwrap_or("");
        if !name.is_empty() && !name.ends_with(':') {
            return name.to_string();
        }
        let fallback = fallback.trim_end_matches(['/', '\\']);
        if !fallback.is_empty() && !fallback.ends_with(':') {
            fallback.to_string()
        } else {
            path.to_string()
        }
    }
}

/// 仅用于比较的本地路径归一化：统一斜杠、去掉末尾斜杠、Windows 下忽略大小写。
pub fn normalize_local(path: &str) -> String {
    let mut s = path.trim().replace('\\', "/");
    while s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    if cfg!(windows) {
        s.to_lowercase()
    } else {
        s
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub alias: String,
    pub group: Option<String>,
    pub tags: Vec<String>,
    pub location: Location,
    /// 用户手写的其他字段，写回时保留。
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Doc {
    pub projects: Vec<Project>,
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GroupView<'a> {
    pub name: Option<String>,
    pub projects: Vec<&'a Project>,
}

/// 按分组整理项目：有名字的分组按首次出现顺序排列，未分组排在最后。
pub fn group_projects(projects: &[Project]) -> Vec<GroupView<'_>> {
    let mut named: Vec<(String, Vec<&Project>)> = Vec::new();
    let mut ungrouped: Vec<&Project> = Vec::new();
    for project in projects {
        match &project.group {
            Some(group) => {
                if let Some((_, list)) = named.iter_mut().find(|(name, _)| name == group) {
                    list.push(project);
                } else {
                    named.push((group.clone(), vec![project]));
                }
            }
            None => ungrouped.push(project),
        }
    }
    let mut out: Vec<GroupView<'_>> = named
        .into_iter()
        .map(|(name, projects)| GroupView {
            name: Some(name),
            projects,
        })
        .collect();
    if !ungrouped.is_empty() {
        out.push(GroupView {
            name: None,
            projects: ungrouped,
        });
    }
    out
}

/// 与侧边栏树一致的展示顺序。
pub fn display_order(projects: &[Project]) -> Vec<&Project> {
    group_projects(projects)
        .into_iter()
        .flat_map(|group| group.projects)
        .collect()
}

fn fnv1a64(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// 项目在 tree 节点中的 id，由位置键稳定生成，不随数组下标变化。
pub fn project_item_id(project: &Project) -> String {
    format!("p:{:016x}", fnv1a64(&project.location.key()))
}

pub fn group_item_id(name: Option<&str>) -> String {
    match name {
        Some(name) => format!("g:{:016x}", fnv1a64(name)),
        None => "g:_none".to_string(),
    }
}

fn push_tag(out: &mut Vec<String>, raw: &str) {
    let tag = raw.trim();
    if !tag.is_empty() && !out.iter().any(|existing| existing == tag) {
        out.push(tag.to_string());
    }
}

fn parse_tags(value: Option<&Value>, index: usize) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    match value {
        None | Some(Value::Null) => {}
        Some(Value::String(text)) => {
            for part in text.split([',', '，']) {
                push_tag(&mut out, part);
            }
        }
        Some(Value::Array(items)) => {
            for item in items {
                let text = item
                    .as_str()
                    .ok_or_else(|| format!("第 {index} 个项目：tags 的每一项都必须是字符串"))?;
                push_tag(&mut out, text);
            }
        }
        Some(_) => {
            return Err(format!(
                "第 {index} 个项目：tags 必须是字符串数组或逗号分隔的字符串"
            ))
        }
    }
    Ok(out)
}

fn validate_remote_path(path: &str) -> Result<(), String> {
    if path.is_empty() || path.len() > 4096 || path.contains('\0') {
        return Err("remote.path 无效".to_string());
    }
    if !path.starts_with('/') {
        return Err("remote.path 必须以 / 开头".to_string());
    }
    if path.split('/').any(|part| part == "..") {
        return Err("remote.path 不能包含 ..".to_string());
    }
    Ok(())
}

fn validate_local_path(path: &str) -> Result<(), String> {
    if path.len() > 4096 || path.contains('\0') {
        return Err("path 无效".to_string());
    }
    if !Path::new(path).is_absolute() {
        return Err("path 必须是绝对路径（SSH 位置请写 remote）".to_string());
    }
    Ok(())
}

fn parse_location(object: &Map<String, Value>, index: usize) -> Result<Location, String> {
    let bad = |message: &str| format!("第 {index} 个项目：{message}");
    match object.get("remote") {
        None | Some(Value::Null) => {}
        Some(Value::Object(remote)) => {
            let host = remote
                .get("host")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|host| !host.is_empty() && !host.contains('\0'))
                .ok_or_else(|| bad("remote.host 必须是非空字符串"))?;
            let path = remote
                .get("path")
                .and_then(Value::as_str)
                .map(str::trim)
                .ok_or_else(|| bad("remote.path 必须是字符串"))?;
            validate_remote_path(path).map_err(|message| bad(&message))?;
            return Ok(Location::Remote {
                host: host.to_string(),
                path: path.to_string(),
            });
        }
        Some(Value::String(host)) => {
            // 兼容 "remote": "me@build" 加顶层 "path" 的简写。
            let host = host.trim();
            if host.is_empty() || host.contains('\0') {
                return Err(bad("remote 不能为空字符串"));
            }
            let path = object
                .get("path")
                .and_then(Value::as_str)
                .map(str::trim)
                .ok_or_else(|| bad("用 remote 指定 SSH 主机时还需要 path 字符串"))?;
            validate_remote_path(path).map_err(|message| bad(&message))?;
            return Ok(Location::Remote {
                host: host.to_string(),
                path: path.to_string(),
            });
        }
        Some(_) => return Err(bad("remote 必须是 { host, path } 对象或主机名字符串")),
    }
    let path = object
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .ok_or_else(|| bad("缺少 path（本地路径）或 remote（SSH 位置）"))?;
    validate_local_path(path).map_err(|message| bad(&message))?;
    Ok(Location::Local {
        path: path.to_string(),
    })
}

fn parse_project(value: &Value, index: usize) -> Result<Project, String> {
    let object = value
        .as_object()
        .ok_or_else(|| format!("第 {index} 个项目必须是对象"))?;
    let mut extra = object.clone();

    let location = parse_location(object, index)?;
    extra.remove("path");
    extra.remove("remote");

    let alias = match object.get("alias") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        Some(_) => return Err(format!("第 {index} 个项目：alias 必须是字符串")),
    };
    extra.remove("alias");
    let alias = alias.unwrap_or_else(|| location.default_alias());

    let group = match object.get("group") {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        Some(_) => return Err(format!("第 {index} 个项目：group 必须是字符串或 null")),
    };
    extra.remove("group");

    let tags = parse_tags(object.get("tags"), index)?;
    extra.remove("tags");

    Ok(Project {
        alias,
        group,
        tags,
        location,
        extra,
    })
}

fn parse_projects(items: &[Value]) -> Result<Vec<Project>, String> {
    let mut projects = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for (index, item) in items.iter().enumerate() {
        let project = parse_project(item, index + 1)?;
        // 同一位置只保留第一条，避免手写重复。
        if seen.insert(project.location.key()) {
            projects.push(project);
        }
    }
    Ok(projects)
}

impl Doc {
    pub fn parse(text: &str) -> Result<Doc, String> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let value: Value =
            serde_json::from_str(text).map_err(|error| format!("JSON 语法错误：{error}"))?;
        match value {
            Value::Array(items) => {
                let projects = parse_projects(&items)?;
                Ok(Doc {
                    projects,
                    extra: Map::new(),
                })
            }
            Value::Object(mut object) => {
                let version = match object.remove("version") {
                    None | Some(Value::Null) => VERSION,
                    Some(Value::Number(number)) => number
                        .as_u64()
                        .and_then(|value| u32::try_from(value).ok())
                        .ok_or_else(|| "version 必须是整数".to_string())?,
                    Some(_) => return Err("version 必须是整数".to_string()),
                };
                if version > VERSION {
                    return Err(format!(
                        "不支持的 version {version}（当前插件只支持 version {VERSION}）"
                    ));
                }
                let projects_value = object
                    .remove("projects")
                    .ok_or_else(|| "缺少 projects 数组".to_string())?;
                let items = projects_value
                    .as_array()
                    .ok_or_else(|| "projects 必须是数组".to_string())?;
                let projects = parse_projects(items)?;
                Ok(Doc {
                    projects,
                    extra: object,
                })
            }
            _ => Err("顶层必须是包含 version 和 projects 的对象".to_string()),
        }
    }

    pub fn to_json(&self) -> String {
        #[derive(Serialize)]
        struct RemoteOut<'a> {
            host: &'a str,
            path: &'a str,
        }

        #[derive(Serialize)]
        struct ProjectOut<'a> {
            alias: &'a str,
            #[serde(skip_serializing_if = "Option::is_none")]
            group: Option<&'a str>,
            #[serde(skip_serializing_if = "<[String]>::is_empty")]
            tags: &'a [String],
            #[serde(skip_serializing_if = "Option::is_none")]
            path: Option<&'a str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            remote: Option<RemoteOut<'a>>,
            #[serde(flatten)]
            extra: &'a Map<String, Value>,
        }

        #[derive(Serialize)]
        struct DocOut<'a> {
            version: u32,
            projects: Vec<ProjectOut<'a>>,
            #[serde(flatten)]
            extra: &'a Map<String, Value>,
        }

        let projects: Vec<ProjectOut<'_>> = self
            .projects
            .iter()
            .map(|project| {
                let (path, remote) = match &project.location {
                    Location::Local { path } => (Some(path.as_str()), None),
                    Location::Remote { host, path } => (
                        None,
                        Some(RemoteOut {
                            host: host.as_str(),
                            path: path.as_str(),
                        }),
                    ),
                };
                ProjectOut {
                    alias: &project.alias,
                    group: project.group.as_deref(),
                    tags: &project.tags,
                    path,
                    remote,
                    extra: &project.extra,
                }
            })
            .collect();
        let out = DocOut {
            version: VERSION,
            projects,
            extra: &self.extra,
        };
        let mut text = serde_json::to_string_pretty(&out).expect("serialize projects.json");
        text.push('\n');
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_minimal_and_fills_defaults() {
        let doc = Doc::parse(
            r#"{
                "projects": [
                    { "path": "C:/Users/me/src/demo" },
                    { "alias": "网关", "group": " 工作 ", "tags": "linux, ssh，linux", "remote": "me@build", "path": "/home/me/gateway" },
                    { "alias": "服务", "tags": ["c++", "c++", " 客户端 "], "remote": { "host": "me@build", "path": "/srv/app" }, "note": "保留我" }
                ]
            }"#,
        )
        .expect("parse");

        assert_eq!(doc.projects.len(), 3);

        let first = &doc.projects[0];
        assert_eq!(first.alias, "demo");
        assert_eq!(first.group, None);
        assert_eq!(first.tags, Vec::<String>::new());
        assert_eq!(
            first.location,
            Location::Local {
                path: "C:/Users/me/src/demo".to_string()
            }
        );

        let second = &doc.projects[1];
        assert_eq!(second.group.as_deref(), Some("工作"));
        assert_eq!(second.tags, vec!["linux".to_string(), "ssh".to_string()]);
        assert_eq!(
            second.location,
            Location::Remote {
                host: "me@build".to_string(),
                path: "/home/me/gateway".to_string()
            }
        );

        let third = &doc.projects[2];
        assert_eq!(third.tags, vec!["c++".to_string(), "客户端".to_string()]);
        assert_eq!(
            third.extra.get("note").and_then(Value::as_str),
            Some("保留我")
        );
    }

    #[test]
    fn rejects_bad_entries_with_index() {
        let error = Doc::parse(r#"{"projects":[{"path":"relative/dir"}]}"#).unwrap_err();
        assert!(error.contains("第 1 个项目"), "{error}");
        assert!(error.contains("绝对路径"), "{error}");

        let error =
            Doc::parse(r#"{"projects":[{"remote":{"host":"h","path":"relative"}}]}"#).unwrap_err();
        assert!(error.contains("第 1 个项目"), "{error}");
        assert!(error.contains("remote.path"), "{error}");

        let error = Doc::parse(r#"{"version":2,"projects":[]}"#).unwrap_err();
        assert!(error.contains("version"), "{error}");
        let error = Doc::parse(r#"{"version":1}"#).unwrap_err();
        assert!(error.contains("projects"), "{error}");
        let error = Doc::parse("{ not json").unwrap_err();
        assert!(error.contains("JSON 语法错误"), "{error}");
    }

    #[test]
    fn dedupes_by_location_and_keeps_first() {
        let doc = Doc::parse(
            r#"{"projects":[
                {"alias":"a","path":"C:\\Work\\Proj\\"},
                {"alias":"b","path":"C:/Work/Proj"},
                {"alias":"c","path":"C:/Work/Other"}
            ]}"#,
        )
        .expect("parse");
        let aliases: Vec<&str> = doc.projects.iter().map(|p| p.alias.as_str()).collect();
        assert_eq!(aliases, vec!["a", "c"]);
    }

    #[test]
    fn round_trips_and_preserves_extra_fields() {
        let doc = Doc::parse(
            r#"{
                "version": 1,
                "owner": "me",
                "projects": [
                    {"alias":"本地","group":"工作","tags":["c++"],"path":"C:/a/b","custom":1},
                    {"alias":"远端","remote":{"host":"me@build","path":"/srv/app"}}
                ]
            }"#,
        )
        .expect("parse");
        let json = doc.to_json();
        let again = Doc::parse(&json).expect("reparse");
        assert_eq!(doc, again);
        assert!(json.contains("\"owner\": \"me\""));
        assert!(json.contains("\"custom\": 1"));
        // 规范的 remote 写法。
        assert!(json.contains("\"remote\": {\n"));
        assert!(!json.contains("\"group\": null"));
        assert!(!json.contains("\"tags\": []"));
    }

    #[test]
    fn strip_bom_and_accept_top_level_array() {
        let doc = Doc::parse("\u{feff}[{\"path\":\"C:/demo\"}]").expect("parse");
        assert_eq!(doc.projects.len(), 1);
    }

    #[test]
    fn groups_keep_first_appearance_and_put_ungrouped_last() {
        let doc = Doc::parse(
            r#"{"projects":[
                {"alias":"u1","path":"C:/u1"},
                {"alias":"b1","group":"B","path":"C:/b1"},
                {"alias":"a1","group":"A","path":"C:/a1"},
                {"alias":"b2","group":"B","path":"C:/b2"},
                {"alias":"u2","path":"C:/u2"},
                {"alias":"a2","group":"A","path":"C:/a2"}
            ]}"#,
        )
        .expect("parse");
        let groups = group_projects(&doc.projects);
        let names: Vec<Option<&str>> = groups.iter().map(|g| g.name.as_deref()).collect();
        assert_eq!(names, vec![Some("B"), Some("A"), None]);
        let order: Vec<&str> = display_order(&doc.projects)
            .iter()
            .map(|p| p.alias.as_str())
            .collect();
        assert_eq!(order, vec!["b1", "b2", "a1", "a2", "u1", "u2"]);
    }

    #[test]
    fn item_ids_are_stable_for_same_location() {
        let a = Project {
            alias: "a".into(),
            group: None,
            tags: vec![],
            location: Location::Local {
                path: "C:/Work/Proj".into(),
            },
            extra: Map::new(),
        };
        let b = Project {
            alias: "b".into(),
            group: Some("x".into()),
            tags: vec!["t".into()],
            location: Location::Local {
                path: "C:\\Work\\Proj\\".into(),
            },
            extra: Map::new(),
        };
        assert_eq!(project_item_id(&a), project_item_id(&b));
        assert_ne!(group_item_id(Some("a")), group_item_id(None));
        assert_ne!(group_item_id(Some("a")), project_item_id(&a));
    }

    #[test]
    fn default_alias_uses_last_segment() {
        let local = Location::Local {
            path: "C:/Users/me/src/demo/".into(),
        };
        assert_eq!(local.default_alias(), "demo");
        let remote = Location::Remote {
            host: "me@build".into(),
            path: "/home/me/gateway".into(),
        };
        assert_eq!(remote.default_alias(), "gateway");
        let root = Location::Remote {
            host: "me@build".into(),
            path: "/".into(),
        };
        assert_eq!(root.default_alias(), "me@build");
    }
}
