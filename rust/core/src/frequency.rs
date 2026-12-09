//! 有序字頻 (ordered frequency) —— 照 JS 物件的鍵序保存的字頻。
//!
//! [`Frequency`] 是 `HashMap`，對只求和、只查表的指標夠用。但有兩件事依賴遍歷次序：
//!
//! - **排序的並列次序。** 簡碼效率按收益降序排字，收益相同的字誰在前，TS 那份
//!   取決於 `Object.entries(字頻)` 的次序（`Array.prototype.sort` 是穩定的）。
//! - **浮點求和的次序。** 同一組數換個次序加，結果可以差一兩個 ULP；存檔是全精度
//!   寫出的，差一個 ULP 也是不同的數。
//!
//! 所以要與網站逐位元一致的函數收這個型別，不收 `HashMap`。
//!
//! # JS 物件的鍵序
//!
//! `Object.entries` 先按數值升序列出「陣列索引」鍵（`"0"`、`"17"` 這種規範的十進制
//! 整數，小於 2³²−1），再按插入次序列出其餘的鍵。JSON 讀進來時，插入次序就是鍵在
//! 文本裏第一次出現的次序，重複的鍵後值蓋前值、位置不動。這裏的每個構造函數最後
//! 都照這條規則排一次。今天的四份字頻表裏沒有數字鍵，這條規則是為使用者自帶的字頻。

use std::collections::HashMap;
use std::fmt;

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

use crate::code_table::Frequency;

/// 有序字頻。次序即 `Object.entries` 的次序。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OrderedFrequency {
    entries: Vec<(String, f64)>,
    index: HashMap<String, usize>,
}

impl OrderedFrequency {
    pub fn new() -> Self {
        Self::default()
    }

    /// 照 JSON 物件的讀入次序建表：重複的鍵後值蓋前值、位置留在第一次出現處，
    /// 最後套用 JS 物件的鍵序（陣列索引鍵按數值升序排在最前）。
    pub fn from_json_order<K, I>(pairs: I) -> Self
    where
        K: Into<String>,
        I: IntoIterator<Item = (K, f64)>,
    {
        let mut table = Self::new();
        for (key, value) in pairs {
            table.set(key.into(), value);
        }
        table.apply_js_key_order();
        table
    }

    /// 絕對頻數歸一化為相對頻率：每個值除以全部值之和。
    ///
    /// 對應 `charFrequencyService.ts:歸一化頻數` 與 CLI 的 `normalizeFreq`：總和按鍵序
    /// 從 0 起逐個加，再逐個相除。總和為 0 時照 JS 得出 NaN 或無窮大，不另作處理。
    pub fn normalized(&self) -> Self {
        let total = self.entries.iter().fold(0.0, |sum, (_, v)| sum + v);
        let mut table = Self::new();
        for (key, value) in &self.entries {
            table.set(key.clone(), value / total);
        }
        table
    }

    /// 繁簡聯合字頻：以簡體為底，繁體的字頻比底下那個大（或底下沒有、或為 0）就
    /// 蓋上去。
    ///
    /// 對應 `charFrequencyService.ts:計算繁簡聯合字頻`：`{ ...簡體 }` 之後逐個
    /// `if (!當前 || 當前 < 繁體) 合併[字] = 繁體`。新字接在簡體那些字後面。
    pub fn merge_max(base: &Self, overlay: &Self) -> Self {
        let mut table = base.clone();
        for (key, value) in &overlay.entries {
            let replace = match table.get(key) {
                None => true,
                Some(current) => current == 0.0 || current.is_nan() || current < *value,
            };
            if replace {
                table.set(key.clone(), *value);
            }
        }
        table.apply_js_key_order();
        table
    }

    pub fn get(&self, key: &str) -> Option<f64> {
        self.index.get(key).map(|&i| self.entries[i].1)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, f64)> + '_ {
        self.entries.iter().map(|(k, v)| (k.as_str(), *v))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 轉成不計次序的 [`Frequency`]，給只查表的那些指標用。值逐個原樣保留。
    pub fn to_frequency(&self) -> Frequency {
        self.entries.iter().cloned().collect()
    }

    fn set(&mut self, key: String, value: f64) {
        match self.index.get(&key) {
            Some(&i) => self.entries[i].1 = value,
            None => {
                self.index.insert(key.clone(), self.entries.len());
                self.entries.push((key, value));
            }
        }
    }

    fn apply_js_key_order(&mut self) {
        if !self.entries.iter().any(|(k, _)| array_index(k).is_some()) {
            return;
        }
        // 穩定排序：陣列索引鍵在前按數值升序，其餘鍵保持插入次序。
        self.entries.sort_by_key(|(k, _)| match array_index(k) {
            Some(n) => (0, n),
            None => (1, 0),
        });
        self.index = self
            .entries
            .iter()
            .enumerate()
            .map(|(i, (k, _))| (k.clone(), i))
            .collect();
    }
}

/// 從 JSON 物件直接讀成有序字頻：鍵序即文本裏的次序（再套 JS 的鍵序規則），不經過
/// 會打亂次序的 `HashMap`。讀進來的是原始值；字頻文件是絕對頻數時，再調
/// [`OrderedFrequency::normalized`]。
impl<'de> Deserialize<'de> for OrderedFrequency {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct OrderedVisitor;

        impl<'de> Visitor<'de> for OrderedVisitor {
            type Value = OrderedFrequency;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("字符 → 數值的 JSON 物件")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut pairs: Vec<(String, f64)> = Vec::new();
                while let Some((key, value)) = map.next_entry::<String, f64>()? {
                    pairs.push((key, value));
                }
                Ok(OrderedFrequency::from_json_order(pairs))
            }
        }

        deserializer.deserialize_map(OrderedVisitor)
    }
}

/// 這個鍵是不是 JS 的陣列索引：規範的十進制整數（無前導零、無符號），小於 2³²−1。
pub(crate) fn array_index(key: &str) -> Option<u64> {
    let bytes = key.as_bytes();
    if bytes.is_empty() || bytes.len() > 10 || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    if bytes.len() > 1 && bytes[0] == b'0' {
        return None;
    }
    let n: u64 = key.parse().ok()?;
    (n < u32::MAX as u64).then_some(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_keys_come_first_like_object_entries() {
        let f = OrderedFrequency::from_json_order([
            ("的", 1.0),
            ("10", 2.0),
            ("是", 3.0),
            ("2", 4.0),
            ("01", 5.0),
            ("4294967295", 6.0),
        ]);
        let keys: Vec<&str> = f.iter().map(|(k, _)| k).collect();
        assert_eq!(keys, vec!["2", "10", "的", "是", "01", "4294967295"]);
        assert_eq!(f.get("10"), Some(2.0));
    }

    #[test]
    fn a_repeated_key_keeps_its_first_position_and_its_last_value() {
        let f = OrderedFrequency::from_json_order([("甲", 1.0), ("乙", 2.0), ("甲", 3.0)]);
        let pairs: Vec<(&str, f64)> = f.iter().collect();
        assert_eq!(pairs, vec![("甲", 3.0), ("乙", 2.0)]);
    }

    #[test]
    fn deserializing_keeps_the_document_order() {
        let f: OrderedFrequency =
            serde_json::from_str(r#"{"是": 3, "的": 5, "7": 1, "是": 4}"#).unwrap();
        let pairs: Vec<(&str, f64)> = f.iter().collect();
        assert_eq!(pairs, vec![("7", 1.0), ("是", 4.0), ("的", 5.0)]);
    }

    #[test]
    fn normalization_divides_by_the_running_sum() {
        let f = OrderedFrequency::from_json_order([("甲", 1.0), ("乙", 3.0)]).normalized();
        assert_eq!(f.get("甲"), Some(0.25));
        assert_eq!(f.get("乙"), Some(0.75));
    }

    #[test]
    fn merge_takes_the_larger_value_and_appends_new_characters() {
        let sc = OrderedFrequency::from_json_order([("的", 0.5), ("么", 0.2), ("空", 0.0)]);
        let tc =
            OrderedFrequency::from_json_order([("麼", 0.3), ("的", 0.4), ("么", 0.6), ("空", 0.1)]);
        let merged = OrderedFrequency::merge_max(&sc, &tc);
        let pairs: Vec<(&str, f64)> = merged.iter().collect();
        assert_eq!(
            pairs,
            vec![("的", 0.5), ("么", 0.6), ("空", 0.1), ("麼", 0.3)]
        );
    }
}
