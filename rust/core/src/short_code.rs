//! 簡碼效率 (short-code efficiency) —— 挑多少個字配簡碼，平均碼長能降到多少。
//!
//! 收攏 `shortCodeEfficiencyService.ts:計算指定字頻下之簡碼效率`。此前只有 TS 一
//! 份，Python 那邊沒有對應實現，所以這是搬家。

use serde::{Deserialize, Serialize};

use crate::code_table::{CodeTable, Frequency};
use crate::frequency::OrderedFrequency;
use crate::js;

/// 某個 N 值下的結果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EfficiencyPoint {
    /// 實際用上簡碼的字數（`min(n, 可用簡碼字數)`）。
    pub short_code_chars: usize,
    /// 字頻加權平均碼長，越小越好。
    pub weighted_code_length: f64,
}

/// 簡碼效率曲線。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShortCodeEfficiency {
    /// 按收益降序排出的簡碼字，取最大 N 個。各 N 值的字串是它的前綴。
    pub ranked_characters: String,
    pub points: Vec<EfficiencyPoint>,
}

struct Candidate {
    character: String,
    short_len: usize,
    full_len: usize,
    frequency: f64,
    gain: f64,
}

/// 計算簡碼效率曲線。
///
/// `short` / `full` 是字符到簡碼／全碼的映射，都應當已經帶上選重鍵——碼長算的是
/// 實際擊鍵數。`max_code_length` 用來判定「這還算不算簡碼」：長度等於全碼最大碼長
/// 的不算。
///
/// 收益 = 字頻 ×（全碼長 − 簡碼長）。按收益降序取前 N 個配簡碼，其餘用全碼。
pub fn short_code_efficiency(
    frequency: &Frequency,
    short: &dyn Fn(&str) -> Option<String>,
    full: &dyn Fn(&str) -> Option<String>,
    max_code_length: usize,
    ns: &[usize],
) -> ShortCodeEfficiency {
    let mut candidates: Vec<Candidate> = Vec::new();

    for (character, &freq) in frequency {
        // NaN 也跳過（TS 的 `|| 0`）。
        if freq.is_nan() || freq <= 0.0 {
            continue;
        }
        let (Some(s), Some(f)) = (short(character), full(character)) else {
            continue;
        };
        let short_len = s.chars().count();
        let full_len = f.chars().count();
        candidates.push(Candidate {
            character: character.clone(),
            short_len,
            full_len,
            frequency: freq,
            gain: freq * (full_len as f64 - short_len as f64),
        });
    }

    // 全碼基線：所有字都用全碼時的加權碼長。
    let baseline: f64 = candidates
        .iter()
        .map(|c| c.frequency * c.full_len as f64)
        .sum();

    let mut eligible: Vec<&Candidate> = candidates
        .iter()
        .filter(|c| c.short_len < c.full_len && c.short_len < max_code_length)
        .collect();
    // 收益相同時按字符排序，好讓結果不依賴 HashMap 的遍歷次序。
    eligible.sort_by(|a, b| {
        b.gain
            .total_cmp(&a.gain)
            .then_with(|| a.character.cmp(&b.character))
    });

    let max_n = ns.iter().copied().max().unwrap_or(0).min(eligible.len());
    let ranked_characters: String = eligible[..max_n]
        .iter()
        .map(|c| c.character.as_str())
        .collect();

    // 前綴和：前 k 個字改用簡碼省下的加權碼長。
    let mut saved = Vec::with_capacity(eligible.len() + 1);
    saved.push(0.0);
    for c in &eligible {
        saved.push(saved.last().unwrap() + c.gain);
    }

    let points = ns
        .iter()
        .map(|&n| {
            let k = n.min(eligible.len());
            EfficiencyPoint {
                short_code_chars: k,
                weighted_code_length: baseline - saved[k],
            }
        })
        .collect();

    ShortCodeEfficiency {
        ranked_characters,
        points,
    }
}

/// 網站與存檔共用的 N 值網格（`shortCodeEfficiencyService.ts:簡碼效率N值列表`）。
///
/// 方案存檔裏存的是這一組，對比頁按 N 值反查 0/25/50/100/200/500 那幾欄。
pub const SITE_N_VALUES: [usize; 28] = [
    0, 5, 10, 25, 50, 75, 100, 150, 200, 250, 300, 400, 500, 600, 700, 800, 900, 1000, 1100, 1200,
    1300, 1400, 1500, 1600, 1700, 1800, 1900, 2000,
];

/// 網站 CLI（`pnpm cli`）不指定網格時的 N 值（`short-code-efficiency.ts:N_VALUES`）。
/// 與 [`SITE_N_VALUES`] 不同，要與存檔對得上就用那一組。
pub const CLI_N_VALUES: [usize; 28] = [
    100, 200, 300, 400, 500, 600, 700, 800, 900, 1000, 1500, 2000, 2500, 3000, 3500, 4000, 4500,
    5000, 6000, 7000, 8000, 9000, 10000, 12000, 15000, 20000, 30000, 50000,
];

/// 網站口徑的一個 N 值結果（存檔的 `N值結果` 一項）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NValueEfficiency {
    /// 請求的 N 值本身（`最有效率的簡碼個數`），不是實際用上簡碼的字數——可用的字
    /// 不足 N 個時兩者不同。
    pub n: usize,
    /// 字頻加權平均碼長（`字頻加權碼長`）：Σ(字頻 × 碼長) ÷ Σ字頻。
    pub weighted_code_length: f64,
}

/// 網站口徑的簡碼效率（存檔的 `某字頻下之簡碼效率`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RankedShortCodeEfficiency {
    /// `完整字符字符串`：按收益排序的前 max(N) 個字（不足則全部）連成的字串。
    pub ranked_characters: String,
    /// `N值結果`，與傳入的 N 值同序。
    pub points: Vec<NValueEfficiency>,
}

struct RankedCandidate<'a> {
    character: &'a str,
    short_len: usize,
    full_len: usize,
    frequency: f64,
    gain: f64,
}

/// 字頻表裏每個「有簡碼也有全碼」的字（字頻 > 0），按字頻的鍵序；再加上其中有效
/// 簡碼按收益降序的排列（下標）。
///
/// 簡碼取簡碼表裏最短的那個編碼、全碼取全碼表裏最長的那個（等長都取先出現的），
/// 長度按 JS 的 UTF-16 碼元——這是 `short-code-efficiency.ts` 建 `shortCodeMap` /
/// `fullCodeMap` 的做法。有效簡碼：簡碼比全碼短、且短於 `max_code_length`。排序是
/// 穩定的，收益相同時保持字頻表的次序（`Array.prototype.sort` 的行為）。
fn rank_short_codes<'a>(
    frequency: &'a OrderedFrequency,
    short: &CodeTable,
    full: &CodeTable,
    max_code_length: usize,
) -> (Vec<RankedCandidate<'a>>, Vec<usize>) {
    let shortest =
        |c: &str| {
            let codes = &short.get(c)?.codes;
            let first = codes.first()?;
            Some(codes.iter().skip(1).fold(first, |a, b| {
                if js::length(a) <= js::length(b) {
                    a
                } else {
                    b
                }
            }))
        };
    let longest =
        |c: &str| {
            let codes = &full.get(c)?.codes;
            let first = codes.first()?;
            Some(codes.iter().skip(1).fold(first, |a, b| {
                if js::length(a) >= js::length(b) {
                    a
                } else {
                    b
                }
            }))
        };

    let mut candidates = Vec::new();
    for (character, freq) in frequency.iter() {
        // NaN 也跳過（TS 的 `|| 0`）。
        if freq.is_nan() || freq <= 0.0 {
            continue;
        }
        let (Some(s), Some(f)) = (shortest(character), longest(character)) else {
            continue;
        };
        if s.is_empty() || f.is_empty() {
            continue;
        }
        let short_len = js::length(s);
        let full_len = js::length(f);
        candidates.push(RankedCandidate {
            character,
            short_len,
            full_len,
            frequency: freq,
            gain: freq * (full_len as f64 - short_len as f64),
        });
    }

    let mut ranked: Vec<usize> = (0..candidates.len())
        .filter(|&i| {
            let c = &candidates[i];
            c.short_len < c.full_len && c.short_len < max_code_length
        })
        .collect();
    ranked.sort_by(|&a, &b| candidates[b].gain.total_cmp(&candidates[a].gain));
    (candidates, ranked)
}

/// 按收益排序的**全部**有效簡碼字（`shortCodeEfficiencyService.ts:取按收益排序的簡碼字符`）。
///
/// 前 N 個就是該字頻下的 top N 簡碼。`short` / `full` 該是帶選重鍵的兩張表
/// （`short_with_selection` / `full_with_selection`）。
pub fn ranked_short_code_characters(
    frequency: &OrderedFrequency,
    short: &CodeTable,
    full: &CodeTable,
    max_code_length: usize,
) -> Vec<String> {
    let (candidates, ranked) = rank_short_codes(frequency, short, full, max_code_length);
    ranked
        .into_iter()
        .map(|i| candidates[i].character.to_string())
        .collect()
}

/// 網站口徑的簡碼效率（`shortCodeEfficiencyService.ts:計算指定字頻下之簡碼效率`），
/// 與網站逐位元一致。
///
/// 與 [`short_code_efficiency`] 的三處不同，都是為了與存檔對得上：
///
/// - 字頻是有序的，收益並列時按字頻表的次序，不按字符排；
/// - 每個 N 值重新按字頻表的次序累加 Σ(字頻 × 碼長) 與 Σ字頻 再相除，不用前綴和；
/// - 結果記請求的 N，不記 `min(N, 可用字數)`。
///
/// 網站傳的是**原始**的 `最大碼長`，沒有派生碼表時那個 `|| 4` 的缺省。
pub fn short_code_efficiency_by_rank(
    frequency: &OrderedFrequency,
    short: &CodeTable,
    full: &CodeTable,
    max_code_length: usize,
    ns: &[usize],
) -> RankedShortCodeEfficiency {
    let (candidates, ranked) = rank_short_codes(frequency, short, full, max_code_length);

    let max_n = ns.iter().copied().max().unwrap_or(0).min(ranked.len());
    let ranked_characters: String = ranked[..max_n]
        .iter()
        .map(|&i| candidates[i].character)
        .collect();

    let mut selected = vec![false; candidates.len()];
    let mut selected_upto = 0;
    let mut sorted_ns: Vec<usize> = ns.to_vec();
    sorted_ns.sort_unstable();
    sorted_ns.dedup();
    let mut by_n = std::collections::HashMap::new();
    for n in sorted_ns {
        let k = n.min(ranked.len());
        while selected_upto < k {
            selected[ranked[selected_upto]] = true;
            selected_upto += 1;
        }
        let mut weighted = 0.0;
        let mut total = 0.0;
        for (i, c) in candidates.iter().enumerate() {
            let len = if selected[i] { c.short_len } else { c.full_len };
            weighted += c.frequency * len as f64;
            total += c.frequency;
        }
        by_n.insert(n, if total > 0.0 { weighted / total } else { 0.0 });
    }

    RankedShortCodeEfficiency {
        ranked_characters,
        points: ns
            .iter()
            .map(|&n| NValueEfficiency {
                n,
                weighted_code_length: by_n[&n],
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn lookup(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    #[test]
    fn taking_more_short_codes_never_makes_it_worse() {
        let frequency: Frequency = [("的", 0.5), ("是", 0.3), ("我", 0.2)]
            .into_iter()
            .map(|(c, f)| (c.to_string(), f))
            .collect();
        let short = lookup(&[("的", "e"), ("是", "i"), ("我", "o")]);
        let full = lookup(&[("的", "dwke"), ("是", "jfhi"), ("我", "trap")]);

        let result = short_code_efficiency(
            &frequency,
            &|c| short.get(c).cloned(),
            &|c| full.get(c).cloned(),
            4,
            &[0, 1, 2, 3],
        );

        // 全用全碼：碼長 4
        assert!((result.points[0].weighted_code_length - 4.0).abs() < 1e-12);
        // 收益最大的是 的（0.5 × 3 = 1.5）
        assert_eq!(result.ranked_characters.chars().next(), Some('的'));
        assert!((result.points[1].weighted_code_length - 2.5).abs() < 1e-12);
        assert!((result.points[3].weighted_code_length - 1.0).abs() < 1e-12);

        let lengths: Vec<f64> = result
            .points
            .iter()
            .map(|p| p.weighted_code_length)
            .collect();
        assert!(lengths.windows(2).all(|w| w[1] <= w[0] + 1e-12));
    }

    #[test]
    fn a_short_code_that_is_not_shorter_is_not_a_short_code() {
        let frequency: Frequency = [("的".to_string(), 1.0)].into_iter().collect();
        let short = lookup(&[("的", "dwke")]);
        let full = lookup(&[("的", "dwke")]);
        let result = short_code_efficiency(
            &frequency,
            &|c| short.get(c).cloned(),
            &|c| full.get(c).cloned(),
            4,
            &[0, 10],
        );
        assert_eq!(result.ranked_characters, "");
        assert!((result.points[1].weighted_code_length - 4.0).abs() < 1e-12);
    }

    #[test]
    fn ranked_efficiency_breaks_ties_by_frequency_order_and_records_the_requested_n() {
        // 甲、乙收益相同（0.25 × 2）：乙在字頻表裏排前面，所以乙先。
        let frequency = OrderedFrequency::from_json_order([
            ("丙", 0.25),
            ("乙", 0.25),
            ("甲", 0.25),
            ("丁", 0.25),
        ]);
        let short =
            CodeTable::from_pairs([("甲", "a_"), ("乙", "b_"), ("丙", "cc_"), ("丁", "dddd")]);
        let full = CodeTable::from_pairs([
            ("甲", "aaaa"),
            ("乙", "bbbb"),
            ("丙", "cccc"),
            ("丁", "dddd"),
        ]);
        let ranked = ranked_short_code_characters(&frequency, &short, &full, 4);
        assert_eq!(ranked, vec!["乙", "甲", "丙"]);

        let r = short_code_efficiency_by_rank(&frequency, &short, &full, 4, &[0, 1, 10]);
        assert_eq!(r.ranked_characters, "乙甲丙");
        assert_eq!(
            r.points[0],
            NValueEfficiency {
                n: 0,
                weighted_code_length: 4.0
            }
        );
        assert_eq!(r.points[1].weighted_code_length, 3.5);
        // N = 10 超過可用的 3 個字：記 10，碼長按 3 個字算。
        assert_eq!(r.points[2].n, 10);
        assert_eq!(
            r.points[2].weighted_code_length,
            (2.0 + 2.0 + 3.0 + 4.0) / 4.0
        );
    }
}
