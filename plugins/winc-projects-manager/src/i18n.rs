//! 界面语言：跟随 Winc 的界面语言，在中文与英文之间切换。
//!
//! `winc/initialize` 会带上当前的 `locale`（如 `zh-CN`、`en-US`）。插件的侧边栏、
//! 弹窗、状态栏与提示都按该语言输出；清单中的名称与设置项由 Winc 按 `locales/` 解析。

/// 插件支持的语言。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Zh,
    En,
}

impl Lang {
    /// `zh` 开头（如 `zh-CN`、`zh-TW`、`zh`）用中文，其余用英文。
    pub fn from_locale(tag: &str) -> Lang {
        if tag.trim().to_ascii_lowercase().starts_with("zh") {
            Lang::Zh
        } else {
            Lang::En
        }
    }

    /// 从两种语言的固定文字中选一条。
    pub fn pick(self, zh: &'static str, en: &'static str) -> &'static str {
        match self {
            Lang::Zh => zh,
            Lang::En => en,
        }
    }
}

/// 选取并格式化一条本地化文字。
///
/// 中文与英文模板并排写出，参数通过 `名字 = 值` 显式传入：
/// `tr!(lang, "保存失败：{error}", "Save failed: {error}", error = error)`。
macro_rules! tr {
    ($lang:expr, $zh:literal, $en:literal $(, $name:ident = $value:expr)* $(,)?) => {
        match $lang {
            $crate::i18n::Lang::Zh => format!($zh $(, $name = $value)*),
            $crate::i18n::Lang::En => format!($en $(, $name = $value)*),
        }
    };
}

pub(crate) use tr;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_language_from_locale() {
        assert_eq!(Lang::from_locale("zh-CN"), Lang::Zh);
        assert_eq!(Lang::from_locale("zh-TW"), Lang::Zh);
        assert_eq!(Lang::from_locale(" ZH "), Lang::Zh);
        assert_eq!(Lang::from_locale("en-US"), Lang::En);
        assert_eq!(Lang::from_locale("fr-FR"), Lang::En);
        assert_eq!(Lang::from_locale(""), Lang::En);
    }

    #[test]
    fn formats_in_both_languages() {
        let zh = tr!(
            Lang::Zh,
            "保存失败：{error}",
            "Save failed: {error}",
            error = "x"
        );
        let en = tr!(
            Lang::En,
            "保存失败：{error}",
            "Save failed: {error}",
            error = "x"
        );
        assert_eq!(zh, "保存失败：x");
        assert_eq!(en, "Save failed: x");
        assert_eq!(Lang::Zh.pick("刷新", "Refresh"), "刷新");
        assert_eq!(Lang::En.pick("刷新", "Refresh"), "Refresh");
    }
}
