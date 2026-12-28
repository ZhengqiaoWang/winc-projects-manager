//! projects.json 的读取、原子写入与备份。

use crate::model::Doc;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// 数据文件路径。可用环境变量 `WINC_PROJECTS_DATA` 指定其他路径（开发与测试用）。
pub fn data_path() -> PathBuf {
    if let Some(path) = env::var_os("WINC_PROJECTS_DATA") {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    data_dir().join("projects.json")
}

fn data_dir() -> PathBuf {
    let base = if cfg!(windows) {
        env::var_os("APPDATA").map(PathBuf::from).or_else(|| {
            env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join("AppData/Roaming"))
        })
    } else if cfg!(target_os = "macos") {
        env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.unwrap_or_else(|| PathBuf::from("."))
        .join("winc-projects-manager")
}

/// 读取并解析数据文件。文件不存在时视为空列表。
pub fn load(path: &Path) -> Result<Doc, String> {
    match fs::read(path) {
        Ok(bytes) => {
            let text = String::from_utf8(bytes)
                .map_err(|_| "projects.json 不是有效的 UTF-8 文本".to_string())?;
            Doc::parse(&text)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Doc::default()),
        Err(error) => Err(format!("无法读取 {}：{error}", path.display())),
    }
}

/// 原子写入：先写临时文件，备份旧文件，再替换目标文件。
pub fn save(path: &Path, doc: &Doc) -> Result<(), String> {
    let dir = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .ok_or_else(|| "数据文件路径无效".to_string())?;
    fs::create_dir_all(dir).map_err(|error| format!("无法创建目录 {}：{error}", dir.display()))?;

    let tmp = with_suffix(path, ".tmp");
    let backup = with_suffix(path, ".bak");
    let text = doc.to_json();
    fs::write(&tmp, text.as_bytes())
        .map_err(|error| format!("无法写入 {}：{error}", tmp.display()))?;

    if path.exists() {
        // 备份失败不阻止保存。
        let _ = fs::copy(path, &backup);
    }
    if let Err(error) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("无法保存 {}：{error}", path.display()));
    }
    Ok(())
}

/// 数据文件尚不存在时写入一个空的数据文件。
pub fn ensure_exists(path: &Path) -> Result<(), String> {
    if path.exists() {
        return Ok(());
    }
    save(path, &Doc::default())
}

/// 在文件名后追加后缀：`projects.json` → `projects.json.tmp`。
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Location, Project};
    use serde_json::Map;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn temp_file(tag: &str) -> PathBuf {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!(
            "winc-projects-test-{}-{}-{n}",
            std::process::id(),
            tag
        ));
        let _ = fs::remove_dir_all(&dir);
        dir.join("projects.json")
    }

    #[test]
    fn missing_file_loads_empty() {
        let path = temp_file("missing");
        let doc = load(&path).expect("load");
        assert!(doc.projects.is_empty());
    }

    #[test]
    fn save_creates_dirs_backup_and_round_trips() {
        let path = temp_file("save");
        let doc = Doc {
            projects: vec![Project {
                alias: "demo".into(),
                group: Some("工作".into()),
                tags: vec!["c++".into()],
                location: Location::Local {
                    path: "C:/Users/me/demo".into(),
                },
                extra: Map::new(),
            }],
            extra: Map::new(),
        };
        save(&path, &doc).expect("save");
        assert!(path.exists());
        assert!(!with_suffix(&path, ".tmp").exists());
        assert_eq!(load(&path).expect("load"), doc);

        let changed = Doc::default();
        save(&path, &changed).expect("save again");
        assert!(with_suffix(&path, ".bak").exists());
        assert_eq!(load(&path).expect("load"), changed);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn corrupt_file_reports_error_without_modifying() {
        let path = temp_file("corrupt");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{ broken").unwrap();
        let error = load(&path).unwrap_err();
        assert!(error.contains("JSON 语法错误"), "{error}");
        // 文件保持原样，供用户修正。
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ broken");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn ensure_exists_creates_empty_doc() {
        let path = temp_file("ensure");
        ensure_exists(&path).expect("ensure");
        let doc = load(&path).expect("load");
        assert!(doc.projects.is_empty());
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"version\": 1"));
        assert!(text.contains("\"projects\": []"));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
