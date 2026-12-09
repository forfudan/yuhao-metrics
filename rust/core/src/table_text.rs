//! 碼表文本 (code-table text) —— 從使用者的碼表文件到四張派生碼表。
//!
//! 搬自網站的 `codeTableService.ts`：`解析原始碼表文本` 是 [`parse_code_table`]，
//! `處理原始碼表` 是 [`derive_tables`]，`讀取碼表文本`（`scripts/recompute-schemes.mts`）
//! 是 [`decode_table_bytes`]。目標是與網站**逐條同序**：四張表的字序、每個字的編碼、
//! 補上去的 `_` 與選重數字，全都一樣。
//!
//! # 與網站一致的幾處細節
//!
//! - 長度與末字符是 JS 的定義（UTF-16 碼元），空白是 ECMAScript 的空白，見 `js.rs`。
//! - 只收單個碼位、且落在 CJK 基本區到擴展 J 區（[`CJK_BLOCKS`]）的字符；詞語、
//!   符號、私用區的字一律跳過。
//! - 「第幾選」按**編碼**數：同一個編碼下第幾個出現的不同字符。同一行重複出現
//!   不佔新位次。
//! - 派生表裏，一個字遇到更長（全碼表）或更短（簡碼表）的編碼時，**先刪再插**——
//!   它在表裏的位置移到末尾。這是 JS `Map` 的 `delete` + `set` 的行為，也是四張表
//!   次序的一部分。
//!
//! # 文件格式
//!
//! `.txt`、`.csv`、`.tsv`、`.yaml`、`.yml` 走的是同一支解析，網站沒有按擴展名分
//! 支。Rime 的 `.dict.yaml` 能解析，是因為檔頭那些行要麼只有一欄、要麼第一欄不是
//! 單個漢字，自然被跳過。
//!
//! [`CJK_BLOCKS`]: crate::charset::CJK_BLOCKS

use std::collections::HashMap;
use std::fmt;

use crate::charset::is_in_charset;
use crate::code_table::CodeTable;
use crate::js;

/// 網站 CLI 收的碼表文件擴展名（小寫，不帶點）。解析不因擴展名而異。
pub const SUPPORTED_EXTENSIONS: &[&str] = &["txt", "csv", "tsv", "yaml", "yml"];

/// 欄與欄之間的分隔符（方案配置的 `碼表元數據.分隔符`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Separator {
    /// `空格`：任意一段連續空白（正則 `\s+`）。
    Space,
    /// `製表符`：一段連續的製表符（正則 `\t+`）。
    Tab,
    /// `逗號`：每個逗號都分一欄，空欄保留。
    Comma,
    /// `分號`：每個分號都分一欄，空欄保留。
    Semicolon,
}

impl Separator {
    /// 由方案配置裏的名字取分隔符。認不得的名字照網站的 `switch` 落到 `default`，
    /// 即 [`Separator::Space`]。
    ///
    /// ⚠️ 名字**缺省**時兩條路不一樣：CLI（`scheme-loader.ts:getCodeTableMeta`）補
    /// `製表符`，重算存檔的 `recompute-schemes.mts` 補 `空格`。缺省值由調用方決定。
    pub fn from_ts_name(name: &str) -> Self {
        match name {
            "製表符" => Self::Tab,
            "逗號" => Self::Comma,
            "分號" => Self::Semicolon,
            _ => Self::Space,
        }
    }
}

/// 第一欄是字符還是編碼（`碼表元數據.第一列類型`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstColumn {
    Character,
    Code,
}

impl FirstColumn {
    /// `字符` 是 [`FirstColumn::Character`]，其餘任何名字都是 [`FirstColumn::Code`]
    /// ——網站寫的是 `if (第一列類型 === '字符') … else …`。缺省值由調用方決定
    /// （CLI 與重算腳本都補 `字符`）。
    pub fn from_ts_name(name: &str) -> Self {
        if name == "字符" {
            Self::Character
        } else {
            Self::Code
        }
    }
}

/// [`parse_code_table`] 的選項。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseOptions {
    pub separator: Separator,
    pub first_column: FirstColumn,
}

/// 原始碼表的一行。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawEntry {
    pub character: String,
    pub code: String,
    /// 第幾選：該編碼下第幾個出現的不同字符，從 1 起。
    pub position: usize,
}

/// 原始碼表：保留下來的行，按文件次序（網站的 `原始碼表型别`，行號即下標）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawTable {
    pub entries: Vec<RawEntry>,
}

/// 解析失敗。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// 一行有效的「單字—編碼」對都沒有。多半是分隔符或第一欄類型設錯了。
    NoEntries,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoEntries => {
                f.write_str("碼表解析後不包含任何有效字符-編碼對，請檢查文件格式和分隔符設置")
            }
        }
    }
}

impl std::error::Error for ParseError {}

/// 把碼表文件的位元組解成文本（`recompute-schemes.mts:讀取碼表文本`）。
///
/// `FF FE` 開頭按 UTF-16LE、`FE FF` 開頭按 UTF-16BE 解（倉庫裏的 `zhedou.txt` 就是
/// UTF-16LE），其餘按 UTF-8 解並去掉一個開頭的 BOM。壞位元組換成 U+FFFD；UTF-16
/// 末尾落單的一個位元組丟掉。
///
/// CLI（`pnpm cli`）只按 UTF-8 讀、不去 BOM，但 BOM 在第一行開頭，會被逐行的
/// `trim()` 去掉，所以 UTF-8 文件兩條路結果相同；UTF-16 文件 CLI 讀不了。
pub fn decode_table_bytes(bytes: &[u8]) -> String {
    let utf16 = |body: &[u8], little_endian: bool| {
        let units: Vec<u16> = body
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| {
                if little_endian {
                    u16::from_le_bytes(pair)
                } else {
                    u16::from_be_bytes(pair)
                }
            })
            .collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xFF, 0xFE, rest @ ..] => utf16(rest, true),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, false),
        _ => {
            let text = String::from_utf8_lossy(bytes);
            if let Some(rest) = text.strip_prefix('\u{FEFF}') {
                return rest.to_string();
            }
            text.into_owned()
        }
    }
}

/// 解析碼表文本（`codeTableService.ts:解析原始碼表文本`）。
///
/// 逐行：按 `\n` 切行，`trim()`，跳過空行與 `#`、`//` 開頭的行；按分隔符切欄，
/// 不足兩欄的跳過；取前兩欄為字符與編碼（次序看 `first_column`），任一為空就跳過；
/// 字符必須是單個碼位且在 CJK 基本區到擴展 J 區之內。第三欄起（字頻、權重）不讀。
///
/// 一行都沒留下時返回 [`ParseError::NoEntries`]——CLI 在這裏報錯退出，重算腳本跳過
/// 這個方案。
pub fn parse_code_table(text: &str, options: &ParseOptions) -> Result<RawTable, ParseError> {
    let mut kept: Vec<(String, String)> = Vec::new();

    for line in text.split('\n') {
        let line = js::trim(line);
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        let mut fields = split_fields(line, options.separator);
        let (Some(first), Some(second)) = (fields.next(), fields.next()) else {
            continue;
        };
        let (character, code) = match options.first_column {
            FirstColumn::Character => (first, second),
            FirstColumn::Code => (second, first),
        };
        if character.is_empty() || code.is_empty() {
            continue;
        }
        if is_single_cjk(character) {
            kept.push((character.to_string(), code.to_string()));
        }
    }

    // 第幾選：每個編碼下按第一次出現的次序給不同的字符編號。
    let mut positions: HashMap<&str, HashMap<&str, usize>> = HashMap::new();
    for (character, code) in &kept {
        let by_char = positions.entry(code.as_str()).or_default();
        let next = by_char.len() + 1;
        by_char.entry(character.as_str()).or_insert(next);
    }

    let entries: Vec<RawEntry> = kept
        .iter()
        .map(|(character, code)| RawEntry {
            character: character.clone(),
            code: code.clone(),
            position: positions[code.as_str()][character.as_str()],
        })
        .collect();

    if entries.is_empty() {
        return Err(ParseError::NoEntries);
    }
    Ok(RawTable { entries })
}

/// 照 JS `line.split(正則)` 切欄。`line` 已經 `trim()` 過，所以空白與製表符兩種
/// 「一段連續分隔符」的切法不會切出首尾的空欄。
fn split_fields(line: &str, separator: Separator) -> Box<dyn Iterator<Item = &str> + '_> {
    match separator {
        Separator::Space => Box::new(line.split(js::is_whitespace).filter(|s| !s.is_empty())),
        Separator::Tab => Box::new(line.split('\t').filter(|s| !s.is_empty())),
        Separator::Comma => Box::new(line.split(',')),
        Separator::Semicolon => Box::new(line.split(';')),
    }
}

/// 單個碼位，且在 CJK 基本區到擴展 J 區之內（`isInCJKToJ`）。
fn is_single_cjk(character: &str) -> bool {
    let mut chars = character.chars();
    chars.next().is_some() && chars.next().is_none() && is_in_charset(character, "cjk_to_j", None)
}

/// [`derive_tables`] 的選項（`碼表處理選項介面`）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeriveOptions {
    /// 方案的最大碼長。0 照網站的 `最大碼長 || 4` 當 4。
    pub max_code_length: usize,
    /// 編碼終止指示符（如 `a o e i u _`）。空表示方案沒有終止指示符。
    pub terminators: Vec<String>,
}

/// 四張派生碼表，每個字恰好一個編碼。
#[derive(Debug, Clone, Default)]
pub struct DerivedTables {
    /// 全碼表：每個字最長的那個編碼（等長取先出現的）。
    pub full: CodeTable,
    /// 簡碼表：每個字最短的那個編碼（等長取先出現的）。
    pub short: CodeTable,
    /// 全碼加選重鍵表：全碼表的編碼補上 `_` 或選重數字，即實際的擊鍵。
    pub full_with_selection: CodeTable,
    /// 簡碼加選重鍵表：簡碼表的編碼補上 `_` 或選重數字。
    pub short_with_selection: CodeTable,
}

/// 由原始碼表生成四張派生表（`codeTableService.ts:處理原始碼表`）。
///
/// 每張表的次序是 JS `Map` 的插入次序：字第一次出現時插入；之後遇到更長（全碼
/// 兩張）或更短（簡碼兩張）的編碼時先刪再插，位置移到末尾。
///
/// 方案配置裏的 `選重鍵表`、`選重編碼化`、`出簡不出全` 都不影響這一步——網站在
/// 這裏只讀最大碼長與終止指示符。`選重鍵表` 到算當量與鍵位熱力時纔用。
pub fn derive_tables(raw: &RawTable, options: &DeriveOptions) -> DerivedTables {
    let max_len = if options.max_code_length == 0 {
        4
    } else {
        options.max_code_length
    };

    let mut full = MovableTable::default();
    let mut short = MovableTable::default();
    let mut full_sel = MovableTable::default();
    let mut short_sel = MovableTable::default();
    // 字 → (目前最長, 目前最短)，長度按 UTF-16 碼元。
    let mut lengths: HashMap<&str, (usize, usize)> = HashMap::new();

    for entry in &raw.entries {
        if !is_single_cjk(&entry.character) {
            continue;
        }
        let character = entry.character.as_str();
        let len = js::length(&entry.code);
        let with_selection =
            code_with_selection(&entry.code, entry.position, max_len, &options.terminators);

        let Some((longest, shortest)) = lengths.get_mut(character) else {
            full.move_to_end(character, &entry.code);
            short.move_to_end(character, &entry.code);
            full_sel.move_to_end(character, &with_selection);
            short_sel.move_to_end(character, &with_selection);
            lengths.insert(character, (len, len));
            continue;
        };
        if len > *longest {
            full.move_to_end(character, &entry.code);
            full_sel.move_to_end(character, &with_selection);
            *longest = len;
        }
        if len < *shortest {
            short.move_to_end(character, &entry.code);
            short_sel.move_to_end(character, &with_selection);
            *shortest = len;
        }
    }

    DerivedTables {
        full: full.into_code_table(),
        short: short.into_code_table(),
        full_with_selection: full_sel.into_code_table(),
        short_with_selection: short_sel.into_code_table(),
    }
}

/// 給一個編碼補上實際要敲的上屏鍵（`codeTableService.ts:生成帶選重鍵的編碼`）。
///
/// - 第 n 選（n > 1）：末尾補數字 n。
/// - 首選，且短於最大碼長：
///   - 方案沒有終止指示符：補 `_`（敲空格上屏）。
///   - 方案有終止指示符：末字符既不是指示符、也不是 `_` 時補 `_`。
/// - 首選且達到最大碼長：不補（四碼自動上屏）。
///
/// 長度按 UTF-16 碼元；末字符在輔助平面時視為不是指示符。`max_code_length` 原樣使用，
/// 不做 0 → 4 的替換（那是 [`derive_tables`] 的事）。
pub fn code_with_selection(
    code: &str,
    position: usize,
    max_code_length: usize,
    terminators: &[String],
) -> String {
    let mut out = code.to_string();
    if position == 1 && js::length(code) < max_code_length {
        let needs_space = terminators.is_empty()
            || match js::last_code_unit(code) {
                None => true,
                Some(last) => last != "_" && !terminators.contains(&last),
            };
        if needs_space {
            out.push('_');
        }
    }
    if position > 1 {
        out.push_str(&position.to_string());
    }
    out
}

/// 有 `delete` + `set` 語義的有序表：重新寫入一個鍵時，它移到末尾。
#[derive(Default)]
struct MovableTable {
    slots: Vec<Option<(String, String)>>,
    index: HashMap<String, usize>,
}

impl MovableTable {
    fn move_to_end(&mut self, character: &str, code: &str) {
        if let Some(old) = self.index.insert(character.to_string(), self.slots.len()) {
            self.slots[old] = None;
        }
        self.slots
            .push(Some((character.to_string(), code.to_string())));
    }

    fn into_code_table(self) -> CodeTable {
        CodeTable::from_pairs(self.slots.into_iter().flatten())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(separator: Separator, first_column: FirstColumn) -> ParseOptions {
        ParseOptions {
            separator,
            first_column,
        }
    }

    fn pairs(table: &CodeTable) -> Vec<(String, String)> {
        table
            .iter()
            .map(|e| (e.character.clone(), e.codes.join("|")))
            .collect()
    }

    fn p(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn skips_comments_words_and_non_cjk_and_numbers_positions_per_code() {
        let text = "\u{FEFF}# 註釋\n// 註釋\n的\tde\t100\n地\tde\n的\tde\n得\tde\n詞語\tcy\na\tx\n\u{E000}\tpua\n\n";
        let raw = parse_code_table(text, &opts(Separator::Tab, FirstColumn::Character)).unwrap();
        let got: Vec<(&str, &str, usize)> = raw
            .entries
            .iter()
            .map(|e| (e.character.as_str(), e.code.as_str(), e.position))
            .collect();
        // 重複的「的 de」仍是一行，但不佔新位次。
        assert_eq!(
            got,
            vec![
                ("的", "de", 1),
                ("地", "de", 2),
                ("的", "de", 1),
                ("得", "de", 3)
            ]
        );
    }

    #[test]
    fn separators_follow_the_js_regexes() {
        // 製表符：一段連續的 tab 是一個分隔；欄內的空格保留。
        let raw = parse_code_table(
            "的\t\tde \t9",
            &opts(Separator::Tab, FirstColumn::Character),
        )
        .unwrap();
        assert_eq!(raw.entries[0].code, "de ");
        // 空格：全形空格也是空白。
        let raw =
            parse_code_table("de\u{3000}的", &opts(Separator::Space, FirstColumn::Code)).unwrap();
        assert_eq!(raw.entries[0].character, "的");
        // 逗號：空欄保留，空的字符欄被跳過。
        let err = parse_code_table(",de\n的,", &opts(Separator::Comma, FirstColumn::Character));
        assert_eq!(err, Err(ParseError::NoEntries));
        // 製表符模式下，用空格分隔的行只有一欄。
        let err = parse_code_table("的 de", &opts(Separator::Tab, FirstColumn::Character));
        assert_eq!(err, Err(ParseError::NoEntries));
    }

    #[test]
    fn ts_names_fall_back_like_the_website() {
        assert_eq!(Separator::from_ts_name("製表符"), Separator::Tab);
        assert_eq!(Separator::from_ts_name("tab"), Separator::Space);
        assert_eq!(FirstColumn::from_ts_name("字符"), FirstColumn::Character);
        assert_eq!(FirstColumn::from_ts_name("編碼"), FirstColumn::Code);
        assert_eq!(FirstColumn::from_ts_name("character"), FirstColumn::Code);
    }

    #[test]
    fn selection_suffixes_follow_terminators_and_max_length() {
        let none: Vec<String> = vec![];
        let aeiou: Vec<String> = ["a", "e", "i", "o", "u", "_"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(code_with_selection("ab", 1, 4, &none), "ab_");
        assert_eq!(code_with_selection("abcd", 1, 4, &none), "abcd");
        assert_eq!(code_with_selection("ab", 2, 4, &none), "ab2");
        assert_eq!(code_with_selection("abcd", 12, 4, &none), "abcd12");
        assert_eq!(code_with_selection("ba", 1, 4, &aeiou), "ba");
        assert_eq!(code_with_selection("bc", 1, 4, &aeiou), "bc_");
        assert_eq!(code_with_selection("b_", 1, 4, &aeiou), "b_");
        assert_eq!(code_with_selection("ba", 3, 4, &aeiou), "ba3");
        // 末字符在輔助平面：JS 的 slice(-1) 是半個代理對，不是任何指示符。
        let astral: Vec<String> = vec!["\u{20000}".into()];
        assert_eq!(
            code_with_selection("x\u{20000}", 1, 4, &astral),
            "x\u{20000}_"
        );
    }

    #[test]
    fn a_longer_or_shorter_code_moves_the_character_to_the_end() {
        let text = "甲\ta\n乙\tbb\n甲\taaa\n丙\tc\n乙\tb\n甲\tzzz\n";
        let raw = parse_code_table(text, &opts(Separator::Tab, FirstColumn::Character)).unwrap();
        let t = derive_tables(
            &raw,
            &DeriveOptions {
                max_code_length: 4,
                terminators: vec![],
            },
        );
        // 甲 遇到更長的 aaa：全碼表裏移到末尾；zzz 等長，不換。
        assert_eq!(
            pairs(&t.full),
            p(&[("乙", "bb"), ("甲", "aaa"), ("丙", "c")])
        );
        // 乙 遇到更短的 b：簡碼表裏移到末尾。
        assert_eq!(pairs(&t.short), p(&[("甲", "a"), ("丙", "c"), ("乙", "b")]));
        assert_eq!(
            pairs(&t.full_with_selection),
            p(&[("乙", "bb_"), ("甲", "aaa_"), ("丙", "c_")])
        );
        assert_eq!(
            pairs(&t.short_with_selection),
            p(&[("甲", "a_"), ("丙", "c_"), ("乙", "b_")])
        );
    }

    #[test]
    fn zero_max_length_means_four() {
        let raw =
            parse_code_table("的\tabcd\n", &opts(Separator::Tab, FirstColumn::Character)).unwrap();
        let t = derive_tables(&raw, &DeriveOptions::default());
        assert_eq!(t.full_with_selection.primary_code("的"), Some("abcd"));
    }

    #[test]
    fn decodes_utf16_with_a_bom_and_strips_a_utf8_bom() {
        let mut le = vec![0xFF, 0xFE];
        for u in "的\tde".encode_utf16() {
            le.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(decode_table_bytes(&le), "的\tde");
        let mut be = vec![0xFE, 0xFF];
        for u in "的\tde".encode_utf16() {
            be.extend_from_slice(&u.to_be_bytes());
        }
        assert_eq!(decode_table_bytes(&be), "的\tde");
        assert_eq!(decode_table_bytes("\u{FEFF}的".as_bytes()), "的");
    }
}
