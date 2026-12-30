//! Winc 最近项目与各窗口打开的项目，来自 `winc/getProjects` 与 `winc/projectsChanged`。

use crate::model::Location;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentProject {
    pub location: Location,
    pub name: String,
    pub pinned: bool,
    /// 最近打开时间（Unix 秒，宿主可能不提供）。
    pub opened_at: Option<u64>,
    /// 正打开着这个项目的 Winc 窗口编号。
    pub window: Option<u64>,
}

/// 解析 `{projects: [...]}`：`winc/getProjects` 的结果与 `winc/projectsChanged` 的参数相同。
/// 跳过位置无法识别的条目，并按位置去重（保留首次出现的顺序）。
pub fn parse_recent(value: &Value) -> Vec<RecentProject> {
    let Some(items) = value.get("projects").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut out: Vec<RecentProject> = Vec::new();
    for item in items {
        let Some(location) = Location::from_host(item) else {
            continue;
        };
        let key = location.key();
        if out.iter().any(|existing| existing.location.key() == key) {
            continue;
        }
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map_or_else(|| location.default_alias(), str::to_string);
        out.push(RecentProject {
            location,
            name,
            pinned: item.get("pinned").and_then(Value::as_bool).unwrap_or(false),
            opened_at: item.get("openedAt").and_then(Value::as_u64).or_else(|| {
                item.get("openedAt")
                    .and_then(Value::as_f64)
                    .map(|n| n as u64)
            }),
            window: item
                .get("window")
                .and_then(Value::as_u64)
                .or_else(|| item.get("window").and_then(Value::as_f64).map(|n| n as u64)),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support;
    use serde_json::json;

    #[test]
    fn parses_recent_projects_and_dedupes_by_location() {
        let local = test_support::local_path("work/demo");
        let value = json!({
            "projects": [
                {"path": local, "remote": null, "name": "Demo", "pinned": true, "openedAt": 1700000000, "window": 2},
                {"path": null, "remote": {"host": "me@build", "path": "/srv/app"}, "name": "Server", "pinned": false, "openedAt": null, "window": null},
                {"path": local, "remote": null, "name": "Duplicate", "pinned": false, "openedAt": null, "window": 3},
                {"path": "", "remote": null, "name": "Invalid", "pinned": false, "openedAt": null, "window": null}
            ]
        });
        let parsed = parse_recent(&value);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].name, "Demo");
        assert!(parsed[0].pinned);
        assert_eq!(parsed[0].opened_at, Some(1700000000));
        assert_eq!(parsed[0].window, Some(2));
        assert_eq!(parsed[1].name, "Server");
        assert_eq!(
            parsed[1].location,
            Location::Remote {
                host: "me@build".to_string(),
                path: "/srv/app".to_string()
            }
        );
        assert_eq!(parsed[1].window, None);
    }

    #[test]
    fn empty_or_invalid_payload_is_empty() {
        assert!(parse_recent(&Value::Null).is_empty());
        assert!(parse_recent(&json!({"projects": "bad"})).is_empty());
        assert!(parse_recent(&json!({"projects": [{"path": null, "remote": null}]})).is_empty());
    }

    #[test]
    fn falls_back_to_default_alias_when_name_missing() {
        let value = json!({
            "projects": [{"path": test_support::local_path("work/demo"), "remote": null}]
        });
        let parsed = parse_recent(&value);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "demo");
    }

    #[test]
    fn tolerates_non_string_metadata_and_numeric_timestamps() {
        let local = test_support::local_path("work/demo");
        let value = json!({
            "projects": [{
                "path": local,
                "remote": null,
                "name": "   ",
                "pinned": "yes",
                "openedAt": 1700000000.0,
                "window": 3.0
            }]
        });
        let parsed = parse_recent(&value);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "demo");
        assert!(!parsed[0].pinned);
        assert_eq!(parsed[0].opened_at, Some(1700000000));
        assert_eq!(parsed[0].window, Some(3));
    }

    #[test]
    fn dedupes_normalized_local_and_remote_locations() {
        let first =
            test_support::native_slashes(&format!("{}Work/Proj/", test_support::LOCAL_ROOT));
        let second = test_support::local_path("Work/Proj");
        let value = json!({
            "projects": [
                {"path": first, "remote": null, "name": "first"},
                {"path": second, "remote": null, "name": "second"},
                {"path": null, "remote": {"host": "me@build", "path": "/srv/app"}, "name": "remote-1"},
                {"path": null, "remote": {"host": "me@build", "path": "/srv/app"}, "name": "remote-2"}
            ]
        });
        let parsed = parse_recent(&value);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].name, "first");
        assert_eq!(parsed[1].name, "remote-1");
    }
}
