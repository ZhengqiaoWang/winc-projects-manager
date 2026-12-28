//! 单元测试用的跨平台路径夹具。
//!
//! 生产代码用 `Path::is_absolute()` 校验本地路径，因此测试不能写死
//! `C:/...` 这样的 Windows 绝对路径，否则在非 Windows 平台上会解析失败。

use serde_json::to_string;

#[cfg(windows)]
pub const LOCAL_ROOT: &str = "C:/";
#[cfg(not(windows))]
pub const LOCAL_ROOT: &str = "/";

/// 生成当前平台的本地绝对路径，如 Windows 上的 `C:/work/demo` 与 Unix 上的 `/work/demo`。
pub fn local_path(rest: &str) -> String {
    format!("{LOCAL_ROOT}{rest}")
}

/// 同上，但返回带引号的 JSON 字符串，方便拼进 JSON 测试夹具。
pub fn local_path_json(rest: &str) -> String {
    to_string(&local_path(rest)).expect("serialize fixture path")
}

/// 按当前平台习惯把 `/` 换成原生分隔符，用于测试路径归一化。
pub fn native_slashes(path: &str) -> String {
    if cfg!(windows) {
        path.replace('/', "\\")
    } else {
        path.to_string()
    }
}
