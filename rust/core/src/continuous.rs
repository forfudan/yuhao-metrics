//! 連續文本當量 (continuous-text speed equivalent) —— 成段文本下的擊鍵速度分佈。
//!
//! 收攏 `yuhao-assess/src/services/continuousEquivalentService.ts`。做法：把語料映射
//! 爲按鍵序列，用蒙特卡洛抽樣截取固定長度的窗口，逐窗口求相鄰碼對的平均當量，得到
//! 當量的分佈。網頁存檔（方案 JSON 的 `測評結果.連續文本當量`）就是這裏算的數，逐位
//! 元組對得上——所以下面幾處看起來多餘的細節一個都不能省：
//!
//! - **下標是 UTF-16 碼元，不是字符。** TS 的 `length`／`substring` 量的是碼元，於是
//!   [`ContinuousStats::corpus_chars`] 是碼元數，窗口可以把一個擴展區漢字切成兩半
//!   （半個代理對查不到按鍵，靜靜跳過）。碼長（簡碼分檔的收益）同理。
//! - **捨入照 JS 的 `Math.round`**（`.5` 一律向上），不是 `f64::round`。
//! - **求和次序照 TS**：窗口內從左到右，均值與方差在升序樣本上從小到大。
//! - **同收益的簡碼保持字頻表的原有次序**（TS 的 `sort` 是穩定的，次序來自
//!   `Object.entries`，即字頻 JSON 的鍵序）。所以字頻在這裏是有序的切片，不是
//!   [`Frequency`](crate::Frequency) 那種哈希表。
//!
//! # 種子
//!
//! 網頁與 `pnpm recompute` 都不傳種子，每一次調用（兩個口徑、五個字頻、每個檔位）
//! 都用同一個 [`DEFAULT_SEED`] 從頭開始——各口徑抽到的是同一批窗口起點，差別全在碼表。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::equivalence::{replace_selection_key, EquivTable, SelectionKeys};
use crate::frequency::OrderedFrequency;

/// 默認窗口長度（字符數）。
pub const DEFAULT_WINDOW: usize = 100;
/// 默認抽樣次數。
pub const DEFAULT_SAMPLES: usize = 20000;
/// 默認隨機種子。
pub const DEFAULT_SEED: u32 = 20260801;
/// 分佈的格點間距：樣本值保留三位小數後歸併。
pub const DISTRIBUTION_STEP: f64 = 0.001;
/// 簡碼分檔的數字檔。某一檔只有在有效簡碼不少於該數時纔算。
pub const SHORT_CODE_TIERS: [usize; 7] = [25, 50, 100, 200, 300, 400, 500];

/// 語料中保留的標點及其按鍵。
const PUNCTUATION_KEYS: [(char, &str); 2] = [('，', ","), ('。', ".")];

/// `\p{Script=Han}` 的碼位範圍，取自 Node 26（Unicode 18.0）的正則引擎。
const HAN_RANGES: [(u32, u32); 21] = [
    (0x2E80, 0x2E99),
    (0x2E9B, 0x2EF3),
    (0x2F00, 0x2FD5),
    (0x3005, 0x3005),
    (0x3007, 0x3007),
    (0x3021, 0x3029),
    (0x3038, 0x303B),
    (0x3400, 0x4DBF),
    (0x4E00, 0x9FFF),
    (0xF900, 0xFA6D),
    (0xFA70, 0xFAD9),
    (0x16FE2, 0x16FE3),
    (0x16FF0, 0x16FF6),
    (0x20000, 0x2A6DF),
    (0x2A700, 0x2B81E),
    (0x2B820, 0x2CEAD),
    (0x2CEB0, 0x2EBE0),
    (0x2EBF0, 0x2EE5D),
    (0x2F800, 0x2FA1D),
    (0x30000, 0x3134A),
    (0x31350, 0x33479),
];

/// 是否屬於漢字書寫系統（`\p{Script=Han}`）。
pub fn is_han(c: char) -> bool {
    let cp = c as u32;
    HAN_RANGES.iter().any(|&(lo, hi)| (lo..=hi).contains(&cp))
}

fn punctuation_key(c: char) -> Option<&'static str> {
    PUNCTUATION_KEYS
        .iter()
        .find(|&&(p, _)| p == c)
        .map(|&(_, k)| k)
}

/// 清洗語料：只保留漢字與「，。」，其餘一律刪除。
pub fn clean_corpus(raw: &str) -> String {
    raw.chars()
        .filter(|&c| punctuation_key(c).is_some() || is_han(c))
        .collect()
}

/// 清洗後的語料，按 UTF-16 碼元存放（窗口按碼元截取，見模塊文檔）。
#[derive(Debug, Clone)]
pub struct Corpus {
    units: Vec<u16>,
}

impl Corpus {
    /// 從原文建立，先做 [`clean_corpus`]。
    pub fn from_raw(raw: &str) -> Self {
        Self::from_cleaned(&clean_corpus(raw))
    }

    /// 從已清洗的文本建立，不再過濾——與 TS 一樣，非漢字也會去查碼表。
    pub fn from_cleaned(cleaned: &str) -> Self {
        Self {
            units: cleaned.encode_utf16().collect(),
        }
    }

    /// 語料長度（UTF-16 碼元數），即存檔裏的 `語料字數`。
    pub fn len(&self) -> usize {
        self.units.len()
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }
}

/// mulberry32 僞隨機數發生器，與 TS 的 `創建隨機發生器` 逐位相同。
#[derive(Debug, Clone)]
pub struct Mulberry32 {
    state: u32,
}

impl Mulberry32 {
    pub fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    /// 下一個 `[0, 1)` 的數。
    pub fn next_f64(&mut self) -> f64 {
        self.state = self.state.wrapping_add(0x6d2b_79f5);
        let mut t = self.state;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        (t ^ (t >> 14)) as f64 / 4_294_967_296.0
    }
}

/// 蒙特卡洛抽樣參數。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SamplingOptions {
    /// 窗口長度（UTF-16 碼元）。
    pub window: usize,
    /// 抽樣次數。
    pub samples: usize,
    pub seed: u32,
}

impl Default for SamplingOptions {
    fn default() -> Self {
        Self {
            window: DEFAULT_WINDOW,
            samples: DEFAULT_SAMPLES,
            seed: DEFAULT_SEED,
        }
    }
}

/// 分佈的緊湊存檔形式：第一個格點、格點間距、各格點的樣本個數（空格點記 0）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompactDistribution {
    #[serde(rename = "起始")]
    pub start: f64,
    #[serde(rename = "步長")]
    pub step: f64,
    #[serde(rename = "個數")]
    pub counts: Vec<u64>,
}

/// 連續文本當量統計。序列化後的鍵名與存檔相同。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContinuousStats {
    /// 有效樣本數（窗口裏至少有一個查得到的碼對）。
    #[serde(rename = "樣本數")]
    pub samples: usize,
    #[serde(rename = "平均數")]
    pub mean: f64,
    #[serde(rename = "中位數")]
    pub median: f64,
    /// 90% 分位數（VaR），線性插值，位置 `(n-1)×0.9`。
    #[serde(rename = "九零分位數")]
    pub var90: f64,
    /// 不小於 VaR 的樣本的均值（CVaR）。
    #[serde(rename = "九零條件分位數")]
    pub cvar90: f64,
    /// 總體標準差（除以 n）。
    #[serde(rename = "標準差")]
    pub std_dev: f64,
    #[serde(rename = "最小值")]
    pub min: f64,
    #[serde(rename = "最大值")]
    pub max: f64,
    #[serde(rename = "分佈")]
    pub distribution: CompactDistribution,
    /// 語料長度（UTF-16 碼元）。
    #[serde(rename = "語料字數")]
    pub corpus_chars: usize,
    #[serde(rename = "窗口長度")]
    pub window: usize,
    /// 碼表覆蓋不到的語料字數，按出現次數計。
    #[serde(rename = "未編碼字數")]
    pub uncoded_chars: usize,
    /// 全部窗口裏當量表查得到的碼對佔比。
    #[serde(rename = "碼對覆蓋率")]
    pub pair_coverage: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContinuousError {
    /// 語料不足一個窗口。
    CorpusShorterThanWindow { corpus: usize, window: usize },
    /// 沒有一個窗口查得到碼對——碼表或當量表多半不對。
    NoValidSamples,
}

impl std::fmt::Display for ContinuousError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CorpusShorterThanWindow { corpus, window } => {
                write!(f, "語料僅 {corpus} 字，不足一個窗口（{window} 字）")
            }
            Self::NoValidSamples => write!(f, "没有得到任何有效樣本，請檢查碼表與當量表"),
        }
    }
}

impl std::error::Error for ContinuousError {}

/// JS 的 `Math.round`：取最近的整數，`.5` 向正無窮。
fn js_round(x: f64) -> f64 {
    let f = x.floor();
    if x - f >= 0.5 {
        f + 1.0
    } else {
        f
    }
}

/// 碼對查表：ASCII 碼對走稠密表，其餘走哈希表。鍵按 UTF-16 碼元取。
struct PairLookup {
    ascii: Vec<Option<f64>>,
    other: HashMap<(u16, u16), f64>,
}

impl PairLookup {
    fn new(equiv: &EquivTable) -> Self {
        let mut ascii = vec![None; 128 * 128];
        let mut other = HashMap::new();
        for (pair, &value) in equiv {
            let units: Vec<u16> = pair.encode_utf16().collect();
            let [a, b] = units[..] else { continue };
            if a < 128 && b < 128 {
                ascii[(a as usize) << 7 | b as usize] = Some(value);
            } else {
                other.insert((a, b), value);
            }
        }
        Self { ascii, other }
    }

    fn get(&self, a: u16, b: u16) -> Option<f64> {
        if a < 128 && b < 128 {
            self.ascii[(a as usize) << 7 | b as usize]
        } else {
            self.other.get(&(a, b)).copied()
        }
    }
}

fn is_high_surrogate(u: u16) -> bool {
    (0xD800..0xDC00).contains(&u)
}

fn is_low_surrogate(u: u16) -> bool {
    (0xDC00..0xE000).contains(&u)
}

/// 每個碼元位置上「從這裏開始的那個字符」的按鍵（UTF-16），以及未編碼字數。
struct KeyIndex {
    /// `(起點, 長度)` 指向 `keys`；`None` ＝ 未編碼，或是代理對的後半。
    at: Vec<Option<(u32, u32)>>,
    keys: Vec<u16>,
    uncoded: usize,
}

impl KeyIndex {
    fn new(units: &[u16], codes: &HashMap<String, String>, selection_keys: &SelectionKeys) -> Self {
        let mut cache: HashMap<u32, Option<(u32, u32)>> = HashMap::new();
        let mut keys: Vec<u16> = Vec::new();
        let mut at = vec![None; units.len()];
        let mut uncoded = 0;

        let mut p = 0;
        while p < units.len() {
            let u = units[p];
            let (cp, width) =
                if is_high_surrogate(u) && p + 1 < units.len() && is_low_surrogate(units[p + 1]) {
                    let cp =
                        0x10000 + (((u as u32) - 0xD800) << 10) + (units[p + 1] as u32 - 0xDC00);
                    (cp, 2)
                } else {
                    (u as u32, 1)
                };
            // 孤立的代理碼元（只有截斷過的文本纔會有）不是字符，查不到也不記未編碼。
            let slot = match char::from_u32(cp) {
                None => None,
                Some(c) => {
                    let slot = *cache.entry(cp).or_insert_with(|| {
                        let key = match punctuation_key(c) {
                            Some(k) => Some(k.to_string()),
                            None => codes
                                .get(c.encode_utf8(&mut [0; 4]) as &str)
                                .filter(|code| !code.is_empty())
                                .map(|code| replace_selection_key(code, selection_keys)),
                        };
                        key.map(|k| {
                            let start = keys.len() as u32;
                            keys.extend(k.encode_utf16());
                            (start, keys.len() as u32 - start)
                        })
                    });
                    if slot.is_none() {
                        uncoded += 1;
                    }
                    slot
                }
            };
            at[p] = slot;
            p += width;
        }

        Self { at, keys, uncoded }
    }

    fn keys_at(&self, p: usize) -> &[u16] {
        match self.at[p] {
            Some((s, l)) => &self.keys[s as usize..(s + l) as usize],
            None => &[],
        }
    }
}

/// 一個窗口 `[start, end)` 的 (總當量, 碼對數, 有效碼對數)。
fn window_sum(
    units: &[u16],
    index: &KeyIndex,
    lookup: &PairLookup,
    start: usize,
    end: usize,
) -> (f64, usize, usize) {
    let mut total = 0.0;
    let mut length = 0usize;
    let mut valid = 0usize;
    let mut prev: Option<u16> = None;

    let mut p = start;
    while p < end {
        let u = units[p];
        let keys: &[u16] = if is_high_surrogate(u) {
            if p + 1 < end && is_low_surrogate(units[p + 1]) {
                let k = index.keys_at(p);
                p += 2;
                k
            } else {
                // 窗口把代理對切開了：半個字符查不到按鍵。
                p += 1;
                &[]
            }
        } else {
            // 低代理碼元走到這裏只可能是孤立的（成對的已被上一步跳過）。
            let k = if is_low_surrogate(u) {
                &[][..]
            } else {
                index.keys_at(p)
            };
            p += 1;
            k
        };
        for &k in keys {
            if let Some(a) = prev {
                if let Some(value) = lookup.get(a, k) {
                    total += value;
                    valid += 1;
                }
            }
            prev = Some(k);
            length += 1;
        }
    }

    (total, length.saturating_sub(1), valid)
}

/// 升序樣本的分位數，線性插值。
fn quantile(sorted: &[f64], q: f64) -> f64 {
    let n = sorted.len();
    match n {
        0 => 0.0,
        1 => sorted[0],
        _ => {
            let pos = (n - 1) as f64 * q;
            let i = pos.floor() as usize;
            let frac = pos - i as f64;
            let lo = sorted[i];
            let hi = sorted[(i + 1).min(n - 1)];
            lo + (hi - lo) * frac
        }
    }
}

/// 不小於門檻的樣本均值；尾部爲空時退化爲門檻本身。
fn tail_mean(sorted: &[f64], threshold: f64) -> f64 {
    let first = sorted.partition_point(|&v| v < threshold);
    if first >= sorted.len() {
        return threshold;
    }
    let mut sum = 0.0;
    for &v in &sorted[first..] {
        sum += v;
    }
    sum / (sorted.len() - first) as f64
}

/// 樣本值保留三位小數歸併，再壓成緊湊形式。
fn compact_distribution(sorted: &[f64]) -> CompactDistribution {
    // 升序樣本捨入後仍是非降的，所以相等的鍵相鄰，順手歸併即可。
    let mut grid: Vec<(f64, u64)> = Vec::new();
    for &v in sorted {
        let key = js_round(v * 1000.0) / 1000.0;
        match grid.last_mut() {
            Some((k, c)) if *k == key => *c += 1,
            _ => grid.push((key, 1)),
        }
    }
    let Some(&(start, _)) = grid.first() else {
        return CompactDistribution {
            start: 0.0,
            step: DISTRIBUTION_STEP,
            counts: Vec::new(),
        };
    };
    let last = grid.last().unwrap().0;
    let points = js_round((last - start) / DISTRIBUTION_STEP) as usize + 1;
    let mut counts = vec![0u64; points];
    for (value, count) in grid {
        let i = js_round((value - start) / DISTRIBUTION_STEP);
        if i >= 0.0 && (i as usize) < points {
            counts[i as usize] += count;
        }
    }
    CompactDistribution {
        start,
        step: DISTRIBUTION_STEP,
        counts,
    }
}

/// 蒙特卡洛計算連續文本當量。
///
/// `codes` 是字符 → 編碼（每字一碼，即「全碼加選重鍵表」或「簡碼加選重鍵表」那一
/// 種已帶選重數字的表），編碼末尾的選重數字在這裏按 `selection_keys` 換成實際按鍵
/// （[`replace_selection_key`]）。`，。` 固定映射爲 `,` `.`，不查碼表。空編碼視同
/// 未編碼。當量表查不到的碼對（例如選重數字）分子分母都不計。
///
/// 起點在 `[0, 語料長度 − 窗口]` 上均勻抽取，窗口 `[起點, 起點 + 窗口)`。
pub fn continuous_equivalent(
    corpus: &Corpus,
    codes: &HashMap<String, String>,
    equiv: &EquivTable,
    selection_keys: &SelectionKeys,
    options: &SamplingOptions,
) -> Result<ContinuousStats, ContinuousError> {
    let units = &corpus.units;
    let m = units.len();
    let window = options.window;
    if m < window {
        return Err(ContinuousError::CorpusShorterThanWindow { corpus: m, window });
    }

    let index = KeyIndex::new(units, codes, selection_keys);
    let lookup = PairLookup::new(equiv);
    let mut rng = Mulberry32::new(options.seed);

    let starts = (m - window + 1) as f64;
    let mut values: Vec<f64> = Vec::with_capacity(options.samples);
    let mut pairs_total = 0usize;
    let mut pairs_valid = 0usize;

    for _ in 0..options.samples {
        let start = (rng.next_f64() * starts).floor() as usize;
        let (total, length, valid) = window_sum(units, &index, &lookup, start, start + window);
        pairs_total += length;
        pairs_valid += valid;
        if valid > 0 {
            values.push(total / valid as f64);
        }
    }

    if values.is_empty() {
        return Err(ContinuousError::NoValidSamples);
    }
    values.sort_by(|a, b| a.total_cmp(b));

    let n = values.len();
    let mut sum = 0.0;
    for &v in &values {
        sum += v;
    }
    let mean = sum / n as f64;
    let mut squares = 0.0;
    for &v in &values {
        let d = v - mean;
        squares += d * d;
    }
    let var90 = quantile(&values, 0.9);

    Ok(ContinuousStats {
        samples: n,
        mean,
        median: quantile(&values, 0.5),
        var90,
        cvar90: tail_mean(&values, var90),
        std_dev: (squares / n as f64).sqrt(),
        min: values[0],
        max: values[n - 1],
        distribution: compact_distribution(&values),
        corpus_chars: m,
        window,
        uncoded_chars: index.uncoded,
        pair_coverage: if pairs_total > 0 {
            pairs_valid as f64 / pairs_total as f64
        } else {
            0.0
        },
    })
}

// ---------------------------------------------------------------------------
// 簡碼分檔
// ---------------------------------------------------------------------------

/// 簡碼分檔的一檔：前 N 個有效簡碼，或全部有效簡碼。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortCodeTier {
    Top(usize),
    All,
}

impl ShortCodeTier {
    /// 存檔裏的鍵：`"25"` … `"500"`，`"全部"`。
    pub fn label(&self) -> String {
        match self {
            Self::Top(n) => n.to_string(),
            Self::All => "全部".to_string(),
        }
    }
}

/// 某一檔的結果。
#[derive(Debug, Clone, PartialEq)]
pub struct TierStats {
    pub tier: ShortCodeTier,
    /// 這一檔真正走簡碼的字數：數字檔等於檔位本身，「全部」等於有效簡碼總數。
    pub short_code_count: usize,
    pub stats: ContinuousStats,
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// 按收益排出有效簡碼字，大者在前。
///
/// 有效簡碼：簡碼比全碼短，且短於 `max_code_length`；收益 = 字頻 ×（全碼長 − 簡碼長），
/// 碼長按 UTF-16 碼元計。`frequency` 字頻 ≤ 0 的字跳過；**收益相同的保持 `frequency`
/// 的次序**（TS 穩定排序，次序來自字頻 JSON 的鍵序），所以字頻要用保序的
/// [`OrderedFrequency`]（歸一化與繁簡聯合見它的 `normalized`、`merge_max`）。
///
/// 與 [`short_code::short_code_efficiency`](crate::short_code::short_code_efficiency)
/// 用同一條收益規則，但那一支同收益時按字符排序，次序不同，所以不共用。
pub fn rank_short_codes(
    frequency: &OrderedFrequency,
    short: &HashMap<String, String>,
    full: &HashMap<String, String>,
    max_code_length: usize,
) -> Vec<String> {
    let mut eligible: Vec<(&str, f64)> = Vec::new();
    for (character, freq) in frequency.iter() {
        // NaN 也跳過（TS 的 `|| 0`）。
        if freq.is_nan() || freq <= 0.0 {
            continue;
        }
        let (Some(s), Some(f)) = (short.get(character), full.get(character)) else {
            continue;
        };
        if s.is_empty() || f.is_empty() {
            continue;
        }
        let (s_len, f_len) = (utf16_len(s), utf16_len(f));
        if s_len < f_len && s_len < max_code_length {
            eligible.push((character, freq * (f_len as f64 - s_len as f64)));
        }
    }
    // 穩定排序，與 TS 的 `(a, b) => b.收益 - a.收益` 同序。
    eligible.sort_by(|a, b| b.1.total_cmp(&a.1));
    eligible.into_iter().map(|(c, _)| c.to_string()).collect()
}

/// 前 `n` 個排好的簡碼字走簡碼，其餘走全碼。
pub fn top_n_code_map(
    full: &HashMap<String, String>,
    short: &HashMap<String, String>,
    ranked: &[String],
    n: usize,
) -> HashMap<String, String> {
    let mut codes = full.clone();
    for character in &ranked[..n.min(ranked.len())] {
        if let Some(code) = short.get(character) {
            codes.insert(character.clone(), code.clone());
        }
    }
    codes
}

/// 一個字頻下各檔的檔位與簡碼字數：不超過有效簡碼數的數字檔，加上「全部」。
pub fn short_code_tiers(ranked_len: usize) -> Vec<(ShortCodeTier, usize)> {
    SHORT_CODE_TIERS
        .iter()
        .filter(|&&n| n <= ranked_len)
        .map(|&n| (ShortCodeTier::Top(n), n))
        .chain(std::iter::once((ShortCodeTier::All, ranked_len)))
        .collect()
}

/// 一個字頻下各檔的連續文本當量（`計算一字頻簡碼分檔當量`）。
///
/// `full` / `short` 是「全碼加選重鍵表」與「簡碼加選重鍵表」（每字一碼）。每一檔
/// 都用同一個 `options`，即同一個種子。
#[allow(clippy::too_many_arguments)]
pub fn short_code_tier_equivalents(
    corpus: &Corpus,
    full: &HashMap<String, String>,
    short: &HashMap<String, String>,
    frequency: &OrderedFrequency,
    max_code_length: usize,
    equiv: &EquivTable,
    selection_keys: &SelectionKeys,
    options: &SamplingOptions,
) -> Result<Vec<TierStats>, ContinuousError> {
    let ranked = rank_short_codes(frequency, short, full, max_code_length);
    short_code_tiers(ranked.len())
        .into_iter()
        .map(|(tier, count)| {
            let codes = top_n_code_map(full, short, &ranked, count);
            Ok(TierStats {
                tier,
                short_code_count: count,
                stats: continuous_equivalent(corpus, &codes, equiv, selection_keys, options)?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn equiv(pairs: &[(&str, f64)]) -> EquivTable {
        pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    #[test]
    fn mulberry32_matches_the_typescript_sequence() {
        // 由 TS 的 `創建隨機發生器(20260801)` 在 Node 裏印出。
        let mut rng = Mulberry32::new(DEFAULT_SEED);
        let expected = [
            0.25129492254927754,
            0.977159610716626,
            0.5359782394953072,
            0.07717855530790985,
            0.9042584367562085,
        ];
        for e in expected {
            assert_eq!(rng.next_f64(), e);
        }
    }

    #[test]
    fn js_round_rounds_halves_up() {
        assert_eq!(js_round(2.5), 3.0);
        assert_eq!(js_round(-2.5), -2.0);
        assert_eq!(js_round(0.49999999999999994), 0.0);
        assert_eq!(js_round(1311.4999), 1311.0);
    }

    #[test]
    fn cleaning_keeps_han_and_the_two_punctuation_marks() {
        assert_eq!(
            clean_corpus("天地，玄黃。Hello 宇宙！〇々𠀀"),
            "天地，玄黃。宇宙〇々𠀀"
        );
    }

    #[test]
    fn a_split_surrogate_pair_contributes_no_keys() {
        // 𠀀 是兩個碼元；窗口 [2, 4) 只拿到它的後半和「乙」。
        let corpus = Corpus::from_cleaned("甲𠀀乙");
        assert_eq!(corpus.len(), 4);
        let codes = map(&[("甲", "ab"), ("𠀀", "cd"), ("乙", "ef")]);
        let index = KeyIndex::new(&corpus.units, &codes, &SelectionKeys::new());
        let lookup = PairLookup::new(&equiv(&[
            ("ab", 1.0),
            ("cd", 1.0),
            ("ef", 1.0),
            ("bc", 1.0),
            ("de", 1.0),
        ]));
        // 整段：abcdef，五個碼對全查得到。
        assert_eq!(
            window_sum(&corpus.units, &index, &lookup, 0, 4),
            (5.0, 5, 5)
        );
        // [2, 4)：只剩 ef；[1, 4) 則是完整的 𠀀 ＋ 乙。
        assert_eq!(
            window_sum(&corpus.units, &index, &lookup, 2, 4),
            (1.0, 1, 1)
        );
        assert_eq!(
            window_sum(&corpus.units, &index, &lookup, 1, 4),
            (3.0, 3, 3)
        );
        // [0, 2)：甲 ＋ 半個 𠀀，只剩 ab。
        assert_eq!(
            window_sum(&corpus.units, &index, &lookup, 0, 2),
            (1.0, 1, 1)
        );
    }

    #[test]
    fn end_to_end_on_a_tiny_corpus() {
        // 七個字、窗口 3：起點只有五種，每種窗口的平均當量都能手算（見下）。
        let corpus = Corpus::from_raw("甲乙，甲乙。丙");
        let codes = map(&[("甲", "df"), ("乙", "jk2"), ("丙", "")]);
        let sel: SelectionKeys = map(&[("2", ";")]);
        let table = equiv(&[
            ("df", 1.0),
            ("fj", 1.2),
            ("jk", 1.4),
            ("k;", 1.6),
            (";,", 1.8),
            (",d", 1.1),
            (";.", 2.0),
        ]);
        let options = SamplingOptions {
            window: 3,
            samples: 200,
            seed: DEFAULT_SEED,
        };
        let stats = continuous_equivalent(&corpus, &codes, &table, &sel, &options).unwrap();
        assert_eq!(stats.corpus_chars, 7);
        assert_eq!(stats.uncoded_chars, 1); // 丙的編碼是空的
        assert_eq!(stats.samples, 200);
        // 起點 0..=4 共五種窗口，各自的平均當量：
        //   甲乙，  d f j k ; ,   → (1.0+1.2+1.4+1.6+1.8)/5 = 1.4
        //   乙，甲  j k ; , d f   → (1.4+1.6+1.8+1.1+1.0)/5 = 1.38
        //   ，甲乙  , d f j k ;   → (1.1+1.0+1.2+1.4+1.6)/5 = 1.26
        //   甲乙。  d f j k ; .   → (1.0+1.2+1.4+1.6+2.0)/5 = 1.44
        //   乙。丙  j k ; .       → (1.4+1.6+2.0)/3 = 1.6667
        assert!((stats.min - 1.26).abs() < 1e-12);
        assert!((stats.max - 5.0 / 3.0).abs() < 1e-12);
        assert_eq!(stats.distribution.start, 1.26);
        assert_eq!(stats.distribution.counts.len(), 408); // 1.260 … 1.667
        assert_eq!(stats.distribution.counts.iter().sum::<u64>(), 200);
        assert_eq!(stats.pair_coverage, 1.0);
        // 同一種子、同一輸入，結果完全相同。
        assert_eq!(
            continuous_equivalent(&corpus, &codes, &table, &sel, &options).unwrap(),
            stats
        );
    }

    #[test]
    fn serialized_keys_match_the_archive() {
        let corpus = Corpus::from_cleaned("甲乙甲");
        let codes = map(&[("甲", "df"), ("乙", "jk")]);
        let table = equiv(&[("df", 1.0), ("fj", 1.2), ("jk", 1.4), ("kd", 1.1)]);
        let options = SamplingOptions {
            window: 2,
            samples: 10,
            ..Default::default()
        };
        let stats = continuous_equivalent(&corpus, &codes, &table, &SelectionKeys::new(), &options)
            .unwrap();
        let value = serde_json::to_value(&stats).unwrap();
        let mut keys: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        let mut expected = vec![
            "樣本數",
            "平均數",
            "中位數",
            "九零分位數",
            "九零條件分位數",
            "標準差",
            "最小值",
            "最大值",
            "分佈",
            "語料字數",
            "窗口長度",
            "未編碼字數",
            "碼對覆蓋率",
        ];
        expected.sort_unstable();
        assert_eq!(keys, expected);
        let mut dist: Vec<&str> = value["分佈"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        dist.sort_unstable();
        assert_eq!(dist, vec!["個數", "步長", "起始"]);
    }

    #[test]
    fn quantile_and_tail_mean_follow_the_typescript_definitions() {
        let v = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
        let q = quantile(&v, 0.9); // 位置 8.1
        assert!((q - 9.1).abs() < 1e-12);
        assert!((tail_mean(&v, q) - 10.0).abs() < 1e-12);
        assert_eq!(tail_mean(&[1.0, 1.0], 2.0), 2.0);
        assert_eq!(quantile(&[3.0], 0.9), 3.0);
    }

    #[test]
    fn errors_mirror_the_typescript_throws() {
        let corpus = Corpus::from_cleaned("甲乙");
        let options = SamplingOptions {
            window: 3,
            ..Default::default()
        };
        assert_eq!(
            continuous_equivalent(
                &corpus,
                &HashMap::new(),
                &EquivTable::new(),
                &SelectionKeys::new(),
                &options
            ),
            Err(ContinuousError::CorpusShorterThanWindow {
                corpus: 2,
                window: 3
            })
        );
        let options = SamplingOptions {
            window: 2,
            samples: 10,
            ..Default::default()
        };
        assert_eq!(
            continuous_equivalent(
                &corpus,
                &HashMap::new(),
                &EquivTable::new(),
                &SelectionKeys::new(),
                &options
            ),
            Err(ContinuousError::NoValidSamples)
        );
    }

    #[test]
    fn ties_in_gain_keep_the_frequency_order_and_tiers_need_enough_short_codes() {
        let frequency = OrderedFrequency::from_json_order([
            ("乙", 0.2),
            ("甲", 0.2),
            ("丙", 0.5),
            ("丁", 0.0),
            ("戊", 0.1),
        ]);
        let full = map(&[
            ("甲", "abcd"),
            ("乙", "efgh"),
            ("丙", "ijkl"),
            ("丁", "mnop"),
            ("戊", "qrst"),
        ]);
        // 戊 的簡碼與全碼一樣長，不算有效簡碼。
        let short = map(&[
            ("甲", "a_"),
            ("乙", "e_"),
            ("丙", "i_"),
            ("丁", "m_"),
            ("戊", "qrst"),
        ]);
        let ranked = rank_short_codes(&frequency, &short, &full, 4);
        assert_eq!(ranked, vec!["丙", "乙", "甲"]);

        let top2 = top_n_code_map(&full, &short, &ranked, 2);
        assert_eq!(top2["丙"], "i_");
        assert_eq!(top2["乙"], "e_");
        assert_eq!(top2["甲"], "abcd");

        assert_eq!(short_code_tiers(3), vec![(ShortCodeTier::All, 3)]);
        let tiers = short_code_tiers(120);
        let labels: Vec<String> = tiers.iter().map(|(t, _)| t.label()).collect();
        assert_eq!(labels, vec!["25", "50", "100", "全部"]);
        assert_eq!(tiers.last().unwrap().1, 120);
    }
}
