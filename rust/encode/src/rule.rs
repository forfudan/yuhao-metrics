//! 單字的取碼規則。
//!
//! 每個字最多動用四個字根，放在 `A` `B` `C` `Z` 四個槽（首、二、三、末）。不足四根時從
//! 後往前填：一根是 `Z`，兩根是 `A` `Z`，三根是 `A` `B` `Z`。每個字根的碼切成 `a` `b`
//! `z` 三段（[`RootCode`](crate::RootCode)）。取碼的一步就是「某個槽的某一段」，寫作
//! `Aa`（首根大碼）、`Zz`（末根末碼）。
//!
//! 規則有三個參數：
//!
//! - 取碼序（[`Rule::order`]）：字母在成品碼裏的次序。
//! - 級別（[`Rule::precedence`]）：碼太長時先丟誰，從末尾丟起。
//! - 最大碼長（[`Rule::max_len`]）。
//!
//! 取碼序裏同一步可以出現兩次，例如 `AaBaCaZaZzZzAz`：只有一根的字，小碼會重複一次。

use std::fmt;
use std::str::FromStr;

use crate::root::Field;
use crate::word::{WordRule, WordView};

/// 字根槽位：首、二、三、末。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Slot {
    A,
    B,
    C,
    Z,
}

impl Slot {
    pub const ALL: [Slot; 4] = [Slot::A, Slot::B, Slot::C, Slot::Z];

    pub fn index(self) -> usize {
        self as usize
    }
}

/// 取碼的一步：某個槽位的某一段碼。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Step(pub Slot, pub Field);

impl Step {
    /// 不同的步驟共有幾種。
    pub const COUNT: usize = Slot::ALL.len() * Field::ALL.len();

    /// 0 到 [`Step::COUNT`] − 1 的編號。編號是固定的，可以寫進文件。
    pub fn index(self) -> usize {
        self.0.index() * Field::ALL.len() + self.1.index()
    }

    /// [`Step::index`] 的反函數。`index` 超出範圍時 panic。
    pub fn from_index(index: usize) -> Self {
        Step(
            Slot::ALL[index / Field::ALL.len()],
            Field::ALL[index % Field::ALL.len()],
        )
    }
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let slot = ['A', 'B', 'C', 'Z'][self.0.index()];
        let field = ['a', 'b', 'z'][self.1.index()];
        write!(f, "{slot}{field}")
    }
}

impl FromStr for Step {
    type Err = RuleError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let step = match *s.as_bytes() {
            [slot, field] => (|| {
                let slot = match slot {
                    b'A' => Slot::A,
                    b'B' => Slot::B,
                    b'C' => Slot::C,
                    b'Z' => Slot::Z,
                    _ => return None,
                };
                let field = match field {
                    b'a' => Field::A,
                    b'b' => Field::B,
                    b'z' => Field::Z,
                    _ => return None,
                };
                Some(Step(slot, field))
            })(),
            _ => None,
        };
        step.ok_or_else(|| RuleError::BadStep {
            text: s.to_string(),
        })
    }
}

/// 把 `AaBaCaZaZz` 切成步驟。空串得到空列表。
pub fn parse_steps(text: &str) -> Result<Vec<Step>, RuleError> {
    if !text.is_ascii() {
        return Err(RuleError::BadStep {
            text: text.to_string(),
        });
    }
    (0..text.len())
        .step_by(2)
        .map(|i| text[i..text.len().min(i + 2)].parse())
        .collect()
}

/// [`parse_steps`] 的反函數。
pub fn steps_to_string(steps: &[Step]) -> String {
    steps.iter().map(Step::to_string).collect()
}

/// 字根多於四個時，`C` 槽取哪一個。四根以內兩者沒有差別。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "toml", derive(serde::Deserialize))]
#[cfg_attr(feature = "toml", serde(rename_all = "snake_case"))]
pub enum ThirdSlot {
    /// 第三根：首二三末。
    #[default]
    Third,
    /// 倒數第二根：首二次末末。徐碼、鄭碼這樣取。
    SecondLast,
}

impl ThirdSlot {
    /// 固定的編號，可以寫進文件。
    pub fn index(self) -> u8 {
        self as u8
    }

    /// [`ThirdSlot::index`] 的反函數，認不得的編號當作 [`ThirdSlot::Third`]。
    pub fn from_index(index: u8) -> Self {
        match index {
            1 => Self::SecondLast,
            _ => Self::Third,
        }
    }
}

/// `count` 個字根時，四個槽各取第幾根。
pub fn slot_roots(count: usize, third: ThirdSlot) -> [Option<usize>; 4] {
    match count {
        0 => [None; 4],
        1 => [None, None, None, Some(0)],
        2 => [Some(0), None, None, Some(1)],
        3 => [Some(0), Some(1), None, Some(2)],
        n => {
            let third = match third {
                ThirdSlot::Third => 2,
                ThirdSlot::SecondLast => n - 2,
            };
            [Some(0), Some(1), Some(third), Some(n - 1)]
        }
    }
}

/// 按取碼序收集有字母的步驟，再按級別從低往高丟，直到不超過 `max_len`。
///
/// 級別表可以重複提到同一步，提一次丟一個，先丟取碼序裏靠後的那個。
pub fn survive(
    order: &[Step],
    precedence: &[Step],
    max_len: usize,
    has: impl Fn(Step) -> bool,
) -> Vec<Step> {
    let mut out = Vec::with_capacity(order.len());
    survive_into(order, precedence, max_len, has, &mut out);
    out
}

/// 同 [`survive`]，寫進 `out`（先清空），反覆調用時不必每次分配。
pub fn survive_into(
    order: &[Step],
    precedence: &[Step],
    max_len: usize,
    has: impl Fn(Step) -> bool,
    out: &mut Vec<Step>,
) {
    out.clear();
    out.extend(order.iter().copied().filter(|step| has(*step)));
    drop_lowest(out, precedence, max_len, |step| *step);
}

/// 同 [`survive`]，但給出的是各步在取碼序裏的下標，重複的步驟因此分得開。
pub fn survive_indices(
    order: &[Step],
    precedence: &[Step],
    max_len: usize,
    has: impl Fn(Step) -> bool,
) -> Vec<usize> {
    let mut out: Vec<usize> = (0..order.len()).filter(|i| has(order[*i])).collect();
    drop_lowest(&mut out, precedence, max_len, |i| order[*i]);
    out
}

fn drop_lowest<T>(
    kept: &mut Vec<T>,
    precedence: &[Step],
    max_len: usize,
    step_of: impl Fn(&T) -> Step,
) {
    for step in precedence.iter().rev() {
        if kept.len() <= max_len {
            break;
        }
        if let Some(at) = kept.iter().rposition(|item| step_of(item) == *step) {
            kept.remove(at);
        }
    }
}

/// 字母替換：某一段裏的字母 `from` 一律換成 `to`。用於字根表與碼表寫法不同的方案。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "toml", derive(serde::Deserialize))]
#[cfg_attr(feature = "toml", serde(deny_unknown_fields))]
pub struct Substitute {
    pub field: Field,
    pub from: char,
    pub to: char,
}

/// 補碼：碼不夠長時重複末碼。要補到幾碼，看這個字本身是不是主字根。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "toml", derive(serde::Deserialize))]
#[cfg_attr(feature = "toml", serde(deny_unknown_fields))]
pub struct Pad {
    /// 這個字是主字根時補到幾碼。
    pub zhugen: usize,
    /// 不是主字根時補到幾碼。
    pub other: usize,
}

/// 一個方案的取碼規則，含構詞法。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    /// 取碼序。
    pub order: Vec<Step>,
    /// 級別，高的在前。與取碼序是同一組步驟。
    pub precedence: Vec<Step>,
    /// 最大碼長。
    pub max_len: usize,
    pub third: ThirdSlot,
    pub pad: Option<Pad>,
    pub substitute: Vec<Substitute>,
    /// 自分割字母：碼裏一出現就上屏。詞語裏除了末字都不取這些字母。
    pub terminators: String,
    /// 構詞法。
    pub word: WordRule,
}

/// [`Rule`] 的借用形式。規則寫成常數的調用方可以直接構造它，不必分配。
#[derive(Debug, Clone, Copy)]
pub struct RuleView<'a> {
    pub order: &'a [Step],
    pub precedence: &'a [Step],
    pub max_len: usize,
    pub third: ThirdSlot,
    pub substitute: &'a [Substitute],
    pub terminators: &'a str,
    pub word: WordView<'a>,
}

impl<'a> RuleView<'a> {
    /// 只有三個基本參數的規則，其餘照 [`Rule::new`] 的默認值。不檢查。
    pub const fn new(order: &'a [Step], precedence: &'a [Step], max_len: usize) -> Self {
        Self {
            order,
            precedence,
            max_len,
            third: ThirdSlot::Third,
            substitute: &[],
            terminators: "",
            word: WordView::TRADITIONAL,
        }
    }

    /// 套用字母替換。
    pub fn substitute(&self, field: Field, letter: u8) -> u8 {
        self.substitute
            .iter()
            .find(|s| s.field == field && s.from == char::from(letter))
            .map_or(letter, |s| s.to as u8)
    }
}

impl Rule {
    /// 級別與取碼序相同、用傳統構詞法的規則。
    pub fn new(order: Vec<Step>, max_len: usize) -> Result<Self, RuleError> {
        Rule {
            precedence: order.clone(),
            order,
            max_len,
            third: ThirdSlot::default(),
            pad: None,
            substitute: Vec::new(),
            terminators: String::new(),
            word: WordRule::default(),
        }
        .checked()
    }

    pub fn view(&self) -> RuleView<'_> {
        RuleView {
            order: &self.order,
            precedence: &self.precedence,
            max_len: self.max_len,
            third: self.third,
            substitute: &self.substitute,
            terminators: &self.terminators,
            word: self.word.view(),
        }
    }

    /// 檢查規則自身是否成立。
    pub fn checked(self) -> Result<Self, RuleError> {
        if self.max_len == 0 {
            return Err(RuleError::ZeroCodeLen);
        }
        if let Some(pad) = self.pad {
            if pad.zhugen > self.max_len || pad.other > self.max_len {
                return Err(RuleError::PadTooLong {
                    pad,
                    max_len: self.max_len,
                });
            }
        }
        // 兩張表不是同一組步驟的話，太長時會有丟不掉的碼。
        let (mut a, mut b) = (self.order.clone(), self.precedence.clone());
        a.sort();
        b.sort();
        if a != b {
            return Err(RuleError::PrecedenceMismatch {
                order: steps_to_string(&self.order),
                precedence: steps_to_string(&self.precedence),
            });
        }
        Ok(self)
    }

    /// 一個字用掉的步驟，`has` 說某一步有沒有字母。
    pub fn surviving_steps(&self, has: impl Fn(Step) -> bool) -> Vec<Step> {
        survive(&self.order, &self.precedence, self.max_len, has)
    }

    /// 四個槽各取第幾根，見 [`slot_roots`]。
    pub fn slots(&self, root_count: usize) -> [Option<usize>; 4] {
        slot_roots(root_count, self.third)
    }

    /// 取碼序的每一步是不是回頭碼：前面出現過同一步，或者槽位比走到過的最遠處靠前。
    pub fn homing(&self) -> Vec<bool> {
        homing(&self.order)
    }

    /// 只換最大碼長。
    pub fn with_max_len(&self, max_len: usize) -> Rule {
        Rule {
            max_len,
            ..self.clone()
        }
    }

    /// 只換取碼序，級別跟着變成一樣。
    pub fn with_order(&self, order: &str) -> Result<Rule, RuleError> {
        let order = parse_steps(order)?;
        Rule {
            precedence: order.clone(),
            order,
            ..self.clone()
        }
        .checked()
    }

    /// 去掉補碼。
    pub fn without_pad(&self) -> Rule {
        Rule {
            pad: None,
            ..self.clone()
        }
    }

    /// 補碼：重複末碼，補到 [`Pad`] 說的長度。`zhugen` 是這個字本身是不是主字根。
    pub fn pad_code(&self, mut code: String, zhugen: bool) -> String {
        let (Some(pad), Some(last)) = (self.pad, code.chars().last()) else {
            return code;
        };
        let target = if zhugen { pad.zhugen } else { pad.other };
        for _ in code.chars().count()..target {
            code.push(last);
        }
        code
    }
}

pub(crate) fn homing(order: &[Step]) -> Vec<bool> {
    let mut furthest: Option<Slot> = None;
    order
        .iter()
        .enumerate()
        .map(|(i, step)| {
            let back = order[..i].contains(step) || furthest.is_some_and(|f| step.0 < f);
            furthest = furthest.max(Some(step.0));
            back
        })
        .collect()
}

#[cfg(feature = "toml")]
mod from_toml {
    use super::*;
    use crate::word::WordToml;

    #[derive(Debug, serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct RuleToml {
        order: String,
        precedence: Option<String>,
        max_len: usize,
        #[serde(default)]
        third: ThirdSlot,
        pad: Option<Pad>,
        #[serde(default)]
        substitute: Vec<Substitute>,
        #[serde(default)]
        terminators: String,
        word: Option<WordToml>,
    }

    impl Rule {
        /// 從 TOML 讀。規則可以在頂層，也可以在 `[encode]` 裏。
        ///
        /// ```toml
        /// order       = "AaBaCaZaZzZzAz"
        /// precedence  = "AaBaCaZaZzAzZz"   # 不寫就等於 order
        /// max_len     = 4
        /// terminators = "aeiou"            # 不寫就是沒有
        ///
        /// [word]                           # 不寫就是傳統構詞法
        /// max_len = 4
        /// ```
        pub fn from_toml(text: &str) -> Result<Self, RuleError> {
            let bad = |e: toml::de::Error| RuleError::Toml {
                message: e.to_string(),
            };
            let mut table: toml::Table = toml::from_str(text).map_err(bad)?;
            let value = table.remove("encode").unwrap_or(toml::Value::Table(table));
            let raw: RuleToml = value.try_into().map_err(bad)?;

            let order = parse_steps(&raw.order)?;
            Rule {
                precedence: match &raw.precedence {
                    Some(text) => parse_steps(text)?,
                    None => order.clone(),
                },
                order,
                max_len: raw.max_len,
                third: raw.third,
                pad: raw.pad,
                substitute: raw.substitute,
                terminators: raw.terminators,
                word: match raw.word {
                    Some(word) => word.build()?,
                    None => WordRule::default(),
                },
            }
            .checked()
        }
    }
}

/// 規則寫錯了。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleError {
    Toml { message: String },
    PadTooLong { pad: Pad, max_len: usize },
    BadStep { text: String },
    BadWordStep { text: String },
    ZeroCodeLen,
    PrecedenceMismatch { order: String, precedence: String },
    WordPrecedenceMismatch { order: String, precedence: String },
}

impl fmt::Display for RuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RuleError::Toml { message } => write!(f, "規則讀不了：{message}"),
            RuleError::BadStep { text } => write!(
                f,
                "`{text}` 不是取碼步驟；一步是槽位 A B C Z 加碼段 a b z，例如 `Aa`"
            ),
            RuleError::ZeroCodeLen => f.write_str("最大碼長不能是 0"),
            RuleError::PadTooLong { pad, max_len } => write!(
                f,
                "補碼補到 {} 或 {} 碼，超過了最大碼長 {max_len}",
                pad.zhugen, pad.other
            ),
            RuleError::BadWordStep { text } => write!(
                f,
                "`{text}` 不是構詞步驟；一步寫作 `C1L2`（某字的第幾個字母）或 `CXRXL1`\
                 （某字某根的某一段）"
            ),
            RuleError::PrecedenceMismatch { order, precedence } => {
                write!(f, "級別 `{precedence}` 與取碼序 `{order}` 不是同一組步驟")
            }
            RuleError::WordPrecedenceMismatch { order, precedence } => write!(
                f,
                "構詞級別 `{precedence}` 與構詞取碼序 `{order}` 不是同一組步驟"
            ),
        }
    }
}

impl std::error::Error for RuleError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(text: &str) -> Vec<Step> {
        parse_steps(text).unwrap()
    }

    fn rule(order: &str, precedence: &str, max_len: usize) -> Rule {
        Rule {
            precedence: steps(precedence),
            ..Rule::new(steps(order), max_len).unwrap()
        }
        .checked()
        .unwrap()
    }

    #[test]
    fn steps_round_trip_and_reject_anything_else() {
        for text in ["", "AaBaCaZaZz", "AaAbBaCaZaZbZz"] {
            assert_eq!(steps_to_string(&steps(text)), text);
        }
        for text in ["aa", "Aq", "A", "AaB", "大碼"] {
            assert!(parse_steps(text).is_err(), "{text}");
        }
    }

    #[test]
    fn step_numbers_are_stable() {
        assert_eq!(steps("AaAbAzBaBbBzCaCbCzZaZbZz"), {
            (0..Step::COUNT).map(Step::from_index).collect::<Vec<_>>()
        });
        for i in 0..Step::COUNT {
            assert_eq!(Step::from_index(i).index(), i);
        }
        for third in [ThirdSlot::Third, ThirdSlot::SecondLast] {
            assert_eq!(ThirdSlot::from_index(third.index()), third);
        }
    }

    #[test]
    fn fewer_than_four_roots_fill_from_the_end() {
        let slots = |n| slot_roots(n, ThirdSlot::Third);
        assert_eq!(slots(1), [None, None, None, Some(0)]);
        assert_eq!(slots(2), [Some(0), None, None, Some(1)]);
        assert_eq!(slots(3), [Some(0), Some(1), None, Some(2)]);
        assert_eq!(slots(6), [Some(0), Some(1), Some(2), Some(5)]);
    }

    #[test]
    fn the_third_slot_only_matters_from_five_roots() {
        for n in 0..=4 {
            assert_eq!(
                slot_roots(n, ThirdSlot::Third),
                slot_roots(n, ThirdSlot::SecondLast)
            );
        }
        assert_eq!(slot_roots(5, ThirdSlot::SecondLast)[2], Some(3));
    }

    #[test]
    fn truncation_drops_the_lowest_ranked_letter_not_the_last_one() {
        let r = rule("AaAbBaCaZaZbZz", "AaAbBaZaCaZbZz", 4);
        assert_eq!(steps_to_string(&r.surviving_steps(|_| true)), "AaAbBaZa");
    }

    #[test]
    fn a_repeated_step_is_dropped_one_at_a_time_from_the_back() {
        let r = rule("AaBaCaZaZzZzAz", "AaBaCaZaZzAzZz", 4);
        assert_eq!(steps_to_string(&r.surviving_steps(|_| true)), "AaBaCaZa");
        assert_eq!(
            steps_to_string(&r.surviving_steps(|s| s.0 == Slot::Z)),
            "ZaZzZz"
        );
        let kept = survive_indices(&r.order, &r.precedence, 4, |s| s.0 != Slot::C);
        assert_eq!(kept, [0, 1, 3, 4]);
    }

    #[test]
    fn homing_marks_repeats_and_steps_back() {
        let r = rule("AaBaCaZaZzZzAz", "AaBaCaZaZzAzZz", 4);
        assert_eq!(r.homing(), [false, false, false, false, false, true, true]);
        assert!(!rule("AaAbBaCaZaZbZz", "AaAbBaCaZaZbZz", 5)
            .homing()
            .contains(&true));
    }

    #[test]
    fn padding_repeats_the_last_letter() {
        let r = Rule {
            pad: Some(Pad {
                zhugen: 3,
                other: 4,
            }),
            ..rule("AaZaZz", "AaZaZz", 4)
        };
        assert_eq!(r.pad_code("fi".into(), true), "fii");
        assert_eq!(r.pad_code("fi".into(), false), "fiii");
        assert_eq!(r.pad_code("fiii".into(), true), "fiii");
        assert_eq!(r.without_pad().pad_code("fi".into(), true), "fi");
    }

    #[test]
    fn inconsistent_rules_are_rejected() {
        assert_eq!(Rule::new(steps("Aa"), 0), Err(RuleError::ZeroCodeLen));
        let base = rule("AaBaZa", "AaBaZa", 4);
        let mismatch = Rule {
            precedence: steps("AaBaZz"),
            ..base.clone()
        };
        assert!(matches!(
            mismatch.checked(),
            Err(RuleError::PrecedenceMismatch { .. })
        ));
        let long = Rule {
            pad: Some(Pad {
                zhugen: 3,
                other: 5,
            }),
            ..base
        };
        assert!(matches!(long.checked(), Err(RuleError::PadTooLong { .. })));
    }

    #[cfg(feature = "toml")]
    #[test]
    fn toml_reads_bare_and_nested_rules() {
        let bare = Rule::from_toml("order = \"AaZa\"\nmax_len = 4\n").unwrap();
        assert_eq!(bare, rule("AaZa", "AaZa", 4));
        let nested = "[encode]\norder = \"AaZa\"\nmax_len = 4\n[other]\nx = 1\n";
        assert_eq!(Rule::from_toml(nested).unwrap(), bare);
        assert!(Rule::from_toml("order = \"AaZa\"\nmax_len = 4\nmaxlen = 4\n").is_err());
    }
}
