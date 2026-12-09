//! 照 JS 字串語義的幾個小工具。
//!
//! 網站那份實現的長度、末字符、空白都是 JS 的定義，與 Rust 的不同：
//!
//! - `String.prototype.length` 數的是 UTF-16 碼元，不是碼位——擴展 B 區的一個字長 2。
//! - `s.slice(-1)` 與 `s[s.length - 1]` 取的是最後一個碼元；末字符在輔助平面時那是
//!   半個代理對，它不等於任何正常的字串。
//! - `trim()` 與正則的 `\s` 認的空白是 ECMAScript 的 WhiteSpace 加 LineTerminator：
//!   比 Rust 的 `char::is_whitespace` 多一個 U+FEFF（BOM），少一個 U+0085。

/// JS 的 `s.length`：UTF-16 碼元數。
pub(crate) fn length(s: &str) -> usize {
    s.encode_utf16().count()
}

/// JS 的 `s.slice(-1)`。末字符在輔助平面時返回 `None`（半個代理對，與任何字串都不
/// 相等）；空串返回 `Some("")`。
pub(crate) fn last_code_unit(s: &str) -> Option<String> {
    match s.chars().next_back() {
        None => Some(String::new()),
        Some(c) if (c as u32) <= 0xFFFF => Some(c.to_string()),
        Some(_) => None,
    }
}

/// ECMAScript 的空白：`trim()` 去掉的、正則 `\s` 匹配的，是同一組字符。
pub(crate) fn is_whitespace(c: char) -> bool {
    match c {
        // WhiteSpace：TAB VT FF SP NBSP ZWNBSP，以及 Unicode Zs 類
        '\t' | '\u{000B}' | '\u{000C}' | ' ' | '\u{00A0}' | '\u{FEFF}' => true,
        '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}' => true,
        // LineTerminator：LF CR LS PS
        '\n' | '\r' | '\u{2028}' | '\u{2029}' => true,
        _ => false,
    }
}

/// JS 的 `s.trim()`。
pub(crate) fn trim(s: &str) -> &str {
    s.trim_matches(is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_counts_utf16_code_units() {
        assert_eq!(length("ab"), 2);
        assert_eq!(length("的"), 1);
        assert_eq!(length("\u{20000}"), 2);
    }

    #[test]
    fn the_last_code_unit_of_a_supplementary_character_matches_nothing() {
        assert_eq!(last_code_unit("ab"), Some("b".to_string()));
        assert_eq!(last_code_unit("a\u{20000}"), None);
        assert_eq!(last_code_unit(""), Some(String::new()));
    }

    #[test]
    fn trim_strips_a_bom_but_not_nel() {
        assert_eq!(trim("\u{FEFF}的\tde\r"), "的\tde");
        assert_eq!(trim("\u{3000}x\u{3000}"), "x");
        assert_eq!(trim("\u{0085}x"), "\u{0085}x");
    }
}
