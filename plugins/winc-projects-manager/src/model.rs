//! 数据模型：projects.json 的解析、归一化与序列化。
//!
//! 为了便于用户直接编辑，解析时尽量宽容（缺省字段、tags 可写成字符串、
//! remote 可写成主机字符串、未知字段原样保留），写回时输出规范格式。

use crate::i18n::{tr, Lang};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::Path;

pub const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    Local { path: String },
    Remote { host: String, path: String },
}

impl Location {
    /// 用于检测位置重复、匹配当前工作区和生成稳定 tree 项 id 的键。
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

    /// 从 Winc 的位置对象解析：`{"path": "...", "remote": null}` 或
    /// `{"path": null, "remote": {"host", "path"}}`。
    pub fn from_host(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        if let Some(remote) = object.get("remote").and_then(Value::as_object) {
            let host = remote.get("host").and_then(Value::as_str).unwrap_or("");
            let path = remote.get("path").and_then(Value::as_str).unwrap_or("");
            if !host.is_empty() && !path.is_empty() {
                return Some(Self::Remote {
                    host: host.to_string(),
                    path: path.to_string(),
                });
            }
        }
        let path = object
            .get("path")
            .and_then(Value::as_str)
            .filter(|path| !path.is_empty())?;
        Some(Self::Local {
            path: path.to_string(),
        })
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

/// Winc 最近项目在侧边栏只读树中的 id。
pub fn recent_item_id(location: &Location) -> String {
    format!("r:{:016x}", fnv1a64(&location.key()))
}

fn push_tag(out: &mut Vec<String>, raw: &str) {
    let tag = raw.trim();
    if !tag.is_empty() && !out.iter().any(|existing| existing == tag) {
        out.push(tag.to_string());
    }
}

fn parse_tags(value: Option<&Value>, index: usize, lang: Lang) -> Result<Vec<String>, String> {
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
                let text = item.as_str().ok_or_else(|| {
                    tr!(
                        lang,
                        "第 {index} 个项目：tags 的每一项都必须是字符串",
                        "Project {index}: every item in tags must be a string",
                        index = index
                    )
                })?;
                push_tag(&mut out, text);
            }
        }
        Some(_) => {
            return Err(tr!(
                lang,
                "第 {index} 个项目：tags 必须是字符串数组或逗号分隔的字符串",
                "Project {index}: tags must be an array of strings or a comma-separated string",
                index = index
            ))
        }
    }
    Ok(out)
}

fn validate_remote_path(path: &str, lang: Lang) -> Result<(), String> {
    if path.is_empty() || path.len() > 4096 || path.contains('\0') {
        return Err(lang
            .pick("remote.path 无效", "remote.path is invalid")
            .to_string());
    }
    if !path.starts_with('/') {
        return Err(lang
            .pick("remote.path 必须以 / 开头", "remote.path must start with /")
            .to_string());
    }
    if path.split('/').any(|part| part == "..") {
        return Err(lang
            .pick("remote.path 不能包含 ..", "remote.path must not contain ..")
            .to_string());
    }
    Ok(())
}

fn validate_local_path(path: &str, lang: Lang) -> Result<(), String> {
    if path.len() > 4096 || path.contains('\0') {
        return Err(lang.pick("path 无效", "path is invalid").to_string());
    }
    if !Path::new(path).is_absolute() {
        return Err(lang
            .pick(
                "path 必须是绝对路径（SSH 位置请写 remote）",
                "path must be an absolute path (use remote for SSH locations)",
            )
            .to_string());
    }
    Ok(())
}

fn parse_location(
    object: &Map<String, Value>,
    index: usize,
    lang: Lang,
) -> Result<Location, String> {
    let bad = |message: String| match lang {
        Lang::Zh => format!("第 {index} 个项目：{message}"),
        Lang::En => format!("Project {index}: {message}"),
    };
    match object.get("remote") {
        None | Some(Value::Null) => {}
        Some(Value::Object(remote)) => {
            let host = remote
                .get("host")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|host| !host.is_empty() && !host.contains('\0'))
                .ok_or_else(|| {
                    bad(lang
                        .pick(
                            "remote.host 必须是非空字符串",
                            "remote.host must be a non-empty string",
                        )
                        .to_string())
                })?;
            let path = remote
                .get("path")
                .and_then(Value::as_str)
                .map(str::trim)
                .ok_or_else(|| {
                    bad(lang
                        .pick("remote.path 必须是字符串", "remote.path must be a string")
                        .to_string())
                })?;
            validate_remote_path(path, lang).map_err(bad)?;
            return Ok(Location::Remote {
                host: host.to_string(),
                path: path.to_string(),
            });
        }
        Some(Value::String(host)) => {
            // 兼容 "remote": "me@build" 加顶层 "path" 的简写。
            let host = host.trim();
            if host.is_empty() || host.contains('\0') {
                return Err(bad(lang
                    .pick(
                        "remote 不能为空字符串",
                        "remote must not be an empty string",
                    )
                    .to_string()));
            }
            let path = object
                .get("path")
                .and_then(Value::as_str)
                .map(str::trim)
                .ok_or_else(|| {
                    bad(lang
                        .pick(
                            "用 remote 指定 SSH 主机时还需要 path 字符串",
                            "a remote host string also needs a path string",
                        )
                        .to_string())
                })?;
            validate_remote_path(path, lang).map_err(bad)?;
            return Ok(Location::Remote {
                host: host.to_string(),
                path: path.to_string(),
            });
        }
        Some(_) => {
            return Err(bad(lang
                .pick(
                    "remote 必须是 { host, path } 对象或主机名字符串",
                    "remote must be a { host, path } object or a host string",
                )
                .to_string()))
        }
    }
    let path = object
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .ok_or_else(|| {
            bad(lang
                .pick(
                    "缺少 path（本地路径）或 remote（SSH 位置）",
                    "missing path (local path) or remote (SSH location)",
                )
                .to_string())
        })?;
    validate_local_path(path, lang).map_err(bad)?;
    Ok(Location::Local {
        path: path.to_string(),
    })
}

fn parse_project(value: &Value, index: usize, lang: Lang) -> Result<Project, String> {
    let object = value.as_object().ok_or_else(|| {
        tr!(
            lang,
            "第 {index} 个项目必须是对象",
            "Project {index} must be an object",
            index = index
        )
    })?;
    let mut extra = object.clone();

    let location = parse_location(object, index, lang)?;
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
        Some(_) => {
            return Err(tr!(
                lang,
                "第 {index} 个项目：alias 必须是字符串",
                "Project {index}: alias must be a string",
                index = index
            ))
        }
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
        Some(_) => {
            return Err(tr!(
                lang,
                "第 {index} 个项目：group 必须是字符串或 null",
                "Project {index}: group must be a string or null",
                index = index
            ))
        }
    };
    extra.remove("group");

    let tags = parse_tags(object.get("tags"), index, lang)?;
    extra.remove("tags");

    Ok(Project {
        alias,
        group,
        tags,
        location,
        extra,
    })
}

fn parse_projects(items: &[Value], lang: Lang) -> Result<Vec<Project>, String> {
    let mut projects = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (index, item) in items.iter().enumerate() {
        let number = index + 1;
        let project = parse_project(item, number, lang)?;
        let key = project.location.key();
        // 同位置重复时报错而不是静默丢弃，避免保存时连带删掉第二条项目的别名、分组与标签。
        if let Some(&first) = seen.get(&key) {
            return Err(tr!(
                lang,
                "第 {number} 个项目与第 {first} 个项目位置重复（{location}）：请手动合并或删除重复条目，避免保存时丢失别名、分组或标签",
                "Project {number} has the same location as project {first} ({location}): merge or remove the duplicate manually to avoid losing its alias, group or tags on save",
                number = number,
                first = first,
                location = project.location.display()
            ));
        }
        seen.insert(key, number);
        projects.push(project);
    }
    Ok(projects)
}

impl Doc {
    pub fn parse(text: &str, lang: Lang) -> Result<Doc, String> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let value: Value = serde_json::from_str(text).map_err(|error| {
            tr!(
                lang,
                "JSON 语法错误：{error}",
                "JSON syntax error: {error}",
                error = error
            )
        })?;
        match value {
            Value::Array(items) => {
                let projects = parse_projects(&items, lang)?;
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
                        .ok_or_else(|| {
                            lang.pick("version 必须是整数", "version must be an integer")
                                .to_string()
                        })?,
                    Some(_) => {
                        return Err(lang
                            .pick("version 必须是整数", "version must be an integer")
                            .to_string())
                    }
                };
                if version > VERSION {
                    return Err(tr!(
                        lang,
                        "不支持的 version {version}（当前插件只支持 version {VERSION}）",
                        "Unsupported version {version} (this plugin only supports version {VERSION})",
                        version = version,
                        VERSION = VERSION
                    ));
                }
                let projects_value = object.remove("projects").ok_or_else(|| {
                    lang.pick("缺少 projects 数组", "missing projects array")
                        .to_string()
                })?;
                let items = projects_value.as_array().ok_or_else(|| {
                    lang.pick("projects 必须是数组", "projects must be an array")
                        .to_string()
                })?;
                let projects = parse_projects(items, lang)?;
                Ok(Doc {
                    projects,
                    extra: object,
                })
            }
            _ => Err(lang
                .pick(
                    "顶层必须是包含 version 和 projects 的对象",
                    "the top level must be an object with version and projects",
                )
                .to_string()),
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
    use crate::test_support;
    use serde_json::to_string;

    fn parse(text: &str) -> Result<Doc, String> {
        Doc::parse(text, Lang::Zh)
    }

    #[test]
    fn parses_minimal_and_fills_defaults() {
        let doc = parse(&format!(
            r#"{{
                "projects": [
                    {{ "path": {} }},
                    {{ "alias": "网关", "group": " 工作 ", "tags": "linux, ssh，linux", "remote": "me@build", "path": "/home/me/gateway" }},
                    {{ "alias": "服务", "tags": ["c++", "c++", " 客户端 "], "remote": {{ "host": "me@build", "path": "/srv/app" }}, "note": "保留我" }}
                ]
            }}"#,
            test_support::local_path_json("Users/me/src/demo")
        ))
        .expect("parse");

        assert_eq!(doc.projects.len(), 3);

        let first = &doc.projects[0];
        assert_eq!(first.alias, "demo");
        assert_eq!(first.group, None);
        assert_eq!(first.tags, Vec::<String>::new());
        assert_eq!(
            first.location,
            Location::Local {
                path: test_support::local_path("Users/me/src/demo")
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
        let error = parse(r#"{"projects":[{"path":"relative/dir"}]}"#).unwrap_err();
        assert!(error.contains("第 1 个项目"), "{error}");
        assert!(error.contains("绝对路径"), "{error}");

        let error =
            parse(r#"{"projects":[{"remote":{"host":"h","path":"relative"}}]}"#).unwrap_err();
        assert!(error.contains("第 1 个项目"), "{error}");
        assert!(error.contains("remote.path"), "{error}");

        let error = parse(r#"{"version":2,"projects":[]}"#).unwrap_err();
        assert!(error.contains("version"), "{error}");
        let error = parse(r#"{"version":1}"#).unwrap_err();
        assert!(error.contains("projects"), "{error}");
        let error = parse("{ not json").unwrap_err();
        assert!(error.contains("JSON 语法错误"), "{error}");
    }

    #[test]
    fn rejects_duplicate_locations_with_index() {
        let first =
            test_support::native_slashes(&format!("{}Work/Proj/", test_support::LOCAL_ROOT));
        let json = format!(
            r#"{{"projects":[
                {{"alias":"a","path":{}}},
                {{"alias":"b","path":{}}},
                {{"alias":"c","path":{}}}
            ]}}"#,
            to_string(&first).expect("serialize"),
            test_support::local_path_json("Work/Proj"),
            test_support::local_path_json("Work/Other"),
        );
        let shown = test_support::local_path("Work/Proj");
        let zh = Doc::parse(&json, Lang::Zh).unwrap_err();
        assert!(zh.contains("第 2 个项目与第 1 个项目位置重复"), "{zh}");
        assert!(zh.contains("合并或删除"), "{zh}");
        assert!(zh.contains(&shown), "{zh}");

        let en = Doc::parse(&json, Lang::En).unwrap_err();
        assert!(
            en.contains("Project 2 has the same location as project 1"),
            "{en}"
        );
        assert!(en.contains("merge or remove the duplicate"), "{en}");
        assert!(en.contains(&shown), "{en}");
    }

    #[test]
    fn round_trips_and_preserves_extra_fields() {
        let doc = parse(&format!(
            r#"{{
                "version": 1,
                "owner": "me",
                "projects": [
                    {{"alias":"本地","group":"工作","tags":["c++"],"path":{},"custom":1}},
                    {{"alias":"远端","remote":{{"host":"me@build","path":"/srv/app"}}}}
                ]
            }}"#,
            test_support::local_path_json("a/b")
        ))
        .expect("parse");
        let json = doc.to_json();
        let again = parse(&json).expect("reparse");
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
        let doc = parse(&format!(
            "\u{feff}[{{\"path\":{}}}]",
            test_support::local_path_json("demo")
        ))
        .expect("parse");
        assert_eq!(doc.projects.len(), 1);
    }

    #[test]
    fn groups_keep_first_appearance_and_put_ungrouped_last() {
        let doc = parse(&format!(
            r#"{{"projects":[
                {{"alias":"u1","path":{}}},
                {{"alias":"b1","group":"B","path":{}}},
                {{"alias":"a1","group":"A","path":{}}},
                {{"alias":"b2","group":"B","path":{}}},
                {{"alias":"u2","path":{}}},
                {{"alias":"a2","group":"A","path":{}}}
            ]}}"#,
            test_support::local_path_json("u1"),
            test_support::local_path_json("b1"),
            test_support::local_path_json("a1"),
            test_support::local_path_json("b2"),
            test_support::local_path_json("u2"),
            test_support::local_path_json("a2"),
        ))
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
                path: test_support::local_path("Work/Proj"),
            },
            extra: Map::new(),
        };
        let b = Project {
            alias: "b".into(),
            group: Some("x".into()),
            tags: vec!["t".into()],
            location: Location::Local {
                path: test_support::native_slashes(&format!(
                    "{}Work/Proj/",
                    test_support::LOCAL_ROOT
                )),
            },
            extra: Map::new(),
        };
        assert_eq!(project_item_id(&a), project_item_id(&b));
        assert_ne!(group_item_id(Some("a")), group_item_id(None));
        assert_ne!(group_item_id(Some("a")), project_item_id(&a));
    }

    #[test]
    fn reports_errors_in_english() {
        let error = Doc::parse(r#"{"projects":[{"path":"relative/dir"}]}"#, Lang::En).unwrap_err();
        assert!(error.contains("Project 1"), "{error}");
        assert!(error.contains("absolute path"), "{error}");

        let error = Doc::parse("{ not json", Lang::En).unwrap_err();
        assert!(error.contains("JSON syntax error"), "{error}");

        let error = Doc::parse(r#"{"version":2,"projects":[]}"#, Lang::En).unwrap_err();
        assert!(error.contains("Unsupported version 2"), "{error}");

        let error = Doc::parse(r#"{"projects":{}}"#, Lang::En).unwrap_err();
        assert!(error.contains("projects must be an array"), "{error}");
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

    #[test]
    fn normalizes_local_paths_and_prefers_remote_in_host_location() {
        assert_eq!(normalize_local("Work/Proj/"), normalize_local("Work\\Proj"));
        assert_eq!(normalize_local("/"), "/");
        if cfg!(windows) {
            assert_eq!(
                normalize_local("C:\\Work\\Proj\\"),
                normalize_local("c:/work/proj")
            );
        }
        assert_eq!(
            Location::from_host(&serde_json::json!({
                "path": "C:/ignored",
                "remote": {"host": "me@build", "path": "/srv/app"}
            })),
            Some(Location::Remote {
                host: "me@build".into(),
                path: "/srv/app".into()
            })
        );
        assert_eq!(
            Location::from_host(&serde_json::json!({
                "path": test_support::local_path("work/demo"),
                "remote": {"host": "", "path": "/srv/app"}
            })),
            Some(Location::Local {
                path: test_support::local_path("work/demo")
            })
        );
    }

    #[test]
    fn rejects_invalid_field_types_and_remote_paths() {
        let cases = [
            r#"{"projects":[{"alias":1,"path":"/work/a"}]}"#,
            r#"{"projects":[{"group":[],"path":"/work/a"}]}"#,
            r#"{"projects":[{"tags":123,"path":"/work/a"}]}"#,
            r#"{"projects":[{"tags":["ok",1],"path":"/work/a"}]}"#,
            r#"{"projects":[{"remote":true,"path":"/work/a"}]}"#,
            r#"{"projects":[{"remote":"me@build"}]}"#,
            r#"{"projects":[{"remote":"me@build","path":"relative"}]}"#,
            r#"{"projects":[{"remote":{"host":"me@build","path":"/srv/../etc"}}]}"#,
            r#"{"projects":[{"remote":{"host":"me@build","path":"/srv/app\u0000"}}]}"#,
            r#"{"projects":[{"path":"/work/a\u0000"}]}"#,
            r#"{"version":1.5,"projects":[]}"#,
            r#"{"version":"1","projects":[]}"#,
            r#"{"version":-1,"projects":[]}"#,
            r#"{"projects":[42]}"#,
            "123",
        ];
        for case in cases {
            let zh = Doc::parse(case, Lang::Zh);
            let en = Doc::parse(case, Lang::En);
            assert!(zh.is_err(), "should reject {case}");
            assert!(en.is_err(), "should reject {case} in English");
            assert!(!en.unwrap_err().contains("第"), "English error for {case}");
        }
    }

    #[test]
    fn detects_duplicate_remote_and_normalized_local_paths() {
        let remote = r#"{"projects":[
            {"alias":"a","remote":{"host":"me@build","path":"/srv/app"}},
            {"alias":"b","remote":{"host":"me@build","path":"/srv/app"}}
        ]}"#;
        assert!(Doc::parse(remote, Lang::Zh)
            .unwrap_err()
            .contains("第 2 个项目与第 1 个项目位置重复"));

        let local =
            test_support::native_slashes(&format!("{}Work/Proj/", test_support::LOCAL_ROOT));
        let json = format!(
            r#"{{"projects":[
                {{"alias":"c","path":{}}},
                {{"alias":"d","path":{}}}
            ]}}"#,
            to_string(&local).unwrap(),
            test_support::local_path_json("Work/Proj")
        );
        assert!(Doc::parse(&json, Lang::En)
            .unwrap_err()
            .contains("Project 2 has the same location as project 1"));
    }
}
