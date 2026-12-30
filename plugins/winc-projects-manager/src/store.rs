//! projects.json 的读取、原子写入与备份。

use crate::i18n::{tr, Lang};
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
    } else {
        env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.unwrap_or_else(|| PathBuf::from("."))
        .join("winc-projects-manager")
}

/// 读取并解析数据文件。文件不存在时视为空列表。
pub fn load(path: &Path, lang: Lang) -> Result<Doc, String> {
    match fs::read(path) {
        Ok(bytes) => {
            let text = String::from_utf8(bytes).map_err(|_| {
                lang.pick(
                    "projects.json 不是有效的 UTF-8 文本",
                    "projects.json is not valid UTF-8 text",
                )
                .to_string()
            })?;
            Doc::parse(&text, lang)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Doc::default()),
        Err(error) => Err(tr!(
            lang,
            "无法读取 {path}：{error}",
            "Cannot read {path}: {error}",
            path = path.display(),
            error = error
        )),
    }
}

/// 原子写入：先写临时文件，备份旧文件，再替换目标文件。
pub fn save(path: &Path, doc: &Doc, lang: Lang) -> Result<(), String> {
    let dir = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .ok_or_else(|| {
            lang.pick("数据文件路径无效", "invalid data file path")
                .to_string()
        })?;
    fs::create_dir_all(dir).map_err(|error| {
        tr!(
            lang,
            "无法创建目录 {dir}：{error}",
            "Cannot create directory {dir}: {error}",
            dir = dir.display(),
            error = error
        )
    })?;

    let tmp = with_suffix(path, ".tmp");
    let backup = with_suffix(path, ".bak");
    let text = doc.to_json();
    fs::write(&tmp, text.as_bytes()).map_err(|error| {
        tr!(
            lang,
            "无法写入 {path}：{error}",
            "Cannot write {path}: {error}",
            path = tmp.display(),
            error = error
        )
    })?;

    if path.exists() {
        // 备份失败不阻止保存。
        let _ = fs::copy(path, &backup);
    }
    if let Err(error) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(tr!(
            lang,
            "无法保存 {path}：{error}",
            "Cannot save {path}: {error}",
            path = path.display(),
            error = error
        ));
    }
    Ok(())
}

/// 数据文件尚不存在时写入一个空的数据文件。
pub fn ensure_exists(path: &Path, lang: Lang) -> Result<(), String> {
    if path.exists() {
        return Ok(());
    }
    save(path, &Doc::default(), lang)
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
    use crate::i18n::Lang;
    use crate::model::{Location, Project};
    use crate::test_support;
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
        let doc = load(&path, Lang::Zh).expect("load");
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
                    path: test_support::local_path("Users/me/demo"),
                },
                extra: Map::new(),
            }],
            extra: Map::new(),
        };
        save(&path, &doc, Lang::Zh).expect("save");
        assert!(path.exists());
        assert!(!with_suffix(&path, ".tmp").exists());
        assert_eq!(load(&path, Lang::Zh).expect("load"), doc);

        let changed = Doc::default();
        save(&path, &changed, Lang::Zh).expect("save again");
        assert!(with_suffix(&path, ".bak").exists());
        assert_eq!(load(&path, Lang::Zh).expect("load"), changed);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn corrupt_file_reports_error_without_modifying() {
        let path = temp_file("corrupt");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{ broken").unwrap();
        let error = load(&path, Lang::Zh).unwrap_err();
        assert!(error.contains("JSON 语法错误"), "{error}");
        // 文件保持原样，供用户修正。
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ broken");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn ensure_exists_creates_empty_doc() {
        let path = temp_file("ensure");
        ensure_exists(&path, Lang::Zh).expect("ensure");
        let doc = load(&path, Lang::Zh).expect("load");
        assert!(doc.projects.is_empty());
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"version\": 1"));
        assert!(text.contains("\"projects\": []"));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn error_language_follows_ui_language() {
        let path = temp_file("corrupt-en");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{ broken").unwrap();
        let error = load(&path, Lang::En).unwrap_err();
        assert!(error.contains("JSON syntax error"), "{error}");
        assert!(!error.contains("语法错误"), "{error}");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn invalid_utf8_reports_error_in_both_languages() {
        let path = temp_file("utf8");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
        let zh = load(&path, Lang::Zh).unwrap_err();
        let en = load(&path, Lang::En).unwrap_err();
        assert!(zh.contains("UTF-8"), "{zh}");
        assert!(en.contains("UTF-8"), "{en}");
        assert!(!en.contains("不是有效的 UTF-8 文本"), "{en}");
        assert_eq!(fs::read(&path).unwrap(), vec![0xff, 0xfe, 0x00]);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn save_reports_error_when_parent_is_a_file() {
        let path = temp_file("parent-file");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let blocker = path.parent().unwrap().with_extension("blocker");
        fs::write(&blocker, b"occupied").unwrap();
        let nested = blocker.join("projects.json");
        let zh = save(&nested, &Doc::default(), Lang::Zh).unwrap_err();
        let en = save(&nested, &Doc::default(), Lang::En).unwrap_err();
        assert!(zh.contains("无法创建目录"), "{zh}");
        assert!(en.contains("Cannot create directory"), "{en}");
        assert_eq!(fs::read(&blocker).unwrap(), b"occupied");
        let _ = fs::remove_dir_all(path.parent().unwrap());
        let _ = fs::remove_file(&blocker);
    }

    #[test]
    fn ensure_exists_does_not_overwrite_existing_file() {
        let path = temp_file("ensure-existing");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{ broken").unwrap();
        ensure_exists(&path, Lang::Zh).expect("ensure");
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ broken");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
