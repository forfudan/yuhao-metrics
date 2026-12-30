//! 構詞法：詞語的取碼規則。
//!
//! 記法有三層槽位（朱氏編碼記法，ZEN）：
//!
//! | 層   | 槽位             | 說明                             |
//! | ---- | ---------------- | -------------------------------- |
//! | 字   | `C1 C2 C3 C4 CX` | 首、二、三、四、末字             |
//! | 字根 | `R1 R2 R3 RX`    | 首、二、三、末根，即 `A B C Z`   |
//! | 字母 | `L1 L2 LX`       | 字根碼的三段，即 `a b z`         |
//!
//! 一步（[`WordStep`]）有兩種寫法：`C1L2` 是首字交出來的第二個字母，`CXRXL1` 是末字末根
//! 的第一段。字數不足時從末尾填起，二字詞只有 `C1` 與 `CX`。
//!
//! 一個構詞法先按 [`WordRule::order`] 收集主碼，超過 [`WordRule::max_len`] 就按
//! [`WordRule::precedence`] 丟；然後從 [`WordRule::extra`] 裏補追加碼，追加碼不佔最大碼長
//! 的額度。除了末字，都不取自分割字母（[`Rule::terminators`](crate::Rule::terminators)），
//! 否則詞打到一半就上屏了。

use std::fmt;
use std::str::FromStr;

use crate::root::Field;
use crate::rule::{steps_to_string, RuleError, Slot, Step};

/// 字槽位：首、二、三、四、末字。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CharSlot {
    C1,
    C2,
    C3,
    C4,
    CX,
}

impl CharSlot {
    pub const ALL: [CharSlot; 5] = [
        CharSlot::C1,
        CharSlot::C2,
        CharSlot::C3,
        CharSlot::C4,
        CharSlot::CX,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    /// 是不是末字。
    pub fn is_final(self) -> bool {
        self == CharSlot::CX
    }

    /// `len` 字詞裏，這個槽位是第幾個字（從 0 起）。末字只歸 `CX`，所以二字詞的 `C2` 是
    /// `None`。
    pub fn char_index(self, len: usize) -> Option<usize> {
        let last = len.checked_sub(1)?;
        if self.is_final() {
            Some(last)
        } else {
            Some(self.index()).filter(|i| *i < last)
        }
    }
}

impl fmt::Display for CharSlot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(["C1", "C2", "C3", "C4", "CX"][self.index()])
    }
}

/// 構詞的一步。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WordStep {
    /// `C1L2`：某字交出來的第幾個字母，從 1 起。
    Letter(CharSlot, usize),
    /// `CXRXL1`：某字某根的某一段。
    Root(CharSlot, Step),
}

impl WordStep {
    pub fn slot(self) -> CharSlot {
        match self {
            WordStep::Letter(slot, _) | WordStep::Root(slot, _) => slot,
        }
    }
}

impl fmt::Display for WordStep {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WordStep::Letter(slot, n) => write!(f, "{slot}L{n}"),
            WordStep::Root(slot, step) => {
                let root = ["1", "2", "3", "X"][step.0.index()];
                let letter = ["1", "2", "X"][step.1.index()];
                write!(f, "{slot}R{root}L{letter}")
            }
        }
    }
}

impl FromStr for WordStep {
    type Err = RuleError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let char_slot = |byte| {
            Some(match byte {
                b'1' => CharSlot::C1,
                b'2' => CharSlot::C2,
                b'3' => CharSlot::C3,
                b'4' => CharSlot::C4,
                b'X' => CharSlot::CX,
                _ => return None,
            })
        };
        let step = match *s.as_bytes() {
            [b'C', c, b'L', n @ b'1'..=b'9'] => {
                char_slot(c).map(|slot| WordStep::Letter(slot, usize::from(n - b'0')))
            }
            [b'C', c, b'R', r, b'L', l] => (|| {
                let root = match r {
                    b'1' => Slot::A,
                    b'2' => Slot::B,
                    b'3' => Slot::C,
                    b'X' => Slot::Z,
                    _ => return None,
                };
                let field = match l {
                    b'1' => Field::A,
                    b'2' => Field::B,
                    b'X' => Field::Z,
                    _ => return None,
                };
                Some(WordStep::Root(char_slot(c)?, Step(root, field)))
            })(),
            _ => None,
        };
        step.ok_or_else(|| RuleError::BadWordStep {
            text: s.to_string(),
        })
    }
}

/// 把 `C1L1C1L2CXRXL1` 切成步驟。空串得到空列表。
pub fn parse_word_steps(text: &str) -> Result<Vec<WordStep>, RuleError> {
    let mut starts: Vec<usize> = text.match_indices('C').map(|(i, _)| i).collect();
    if !text.is_empty() && starts.first() != Some(&0) {
        return Err(RuleError::BadWordStep {
            text: text.to_string(),
        });
    }
    starts.push(text.len());
    starts
        .windows(2)
        .map(|w| text[w[0]..w[1]].parse())
        .collect()
}

/// [`parse_word_steps`] 的反函數。
pub fn word_steps_to_string(steps: &[WordStep]) -> String {
    steps.iter().map(WordStep::to_string).collect()
}

/// 傳統構詞法的取碼序。
pub const TRADITIONAL_ORDER: &str = "C1L1C1L2C2L1C3L1CXL1CXL2CXL3";

/// 傳統構詞法的級別。
pub const TRADITIONAL_PRECEDENCE: &str = "C1L1C2L1C3L1CXL1CXL2C1L2CXL3";

/// 一個構詞法。默認是傳統構詞法：二字詞各取前兩碼；三字詞前兩字各一碼、末字兩碼；四字
/// 以上取首、二、三、末字各一碼。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordRule {
    /// 取碼序，含追加碼的步驟。
    pub order: Vec<WordStep>,
    /// 主碼的級別，高的在前。
    pub precedence: Vec<WordStep>,
    /// 主碼的最大碼長。
    pub max_len: usize,
    /// 追加碼的步驟，按優先次序。取第一個還沒取過的字母，位置由取碼序決定。
    pub extra: Vec<WordStep>,
    /// 最多追加幾碼。
    pub extra_len: usize,
    /// 一個字按什麼次序交出字母。
    ///
    /// `None` 是按單字編碼的次序。`Some` 是一張級別表：詞語要幾個字母，就按這張表留下
    /// 幾個。兩者在取不滿一個字時纔不同。
    pub letter_precedence: Option<Vec<Step>>,
}

/// [`WordRule`] 的借用形式。
#[derive(Debug, Clone, Copy)]
pub struct WordView<'a> {
    pub order: &'a [WordStep],
    pub precedence: &'a [WordStep],
    pub max_len: usize,
    pub extra: &'a [WordStep],
    pub extra_len: usize,
    pub letter_precedence: Option<&'a [Step]>,
}

impl WordView<'static> {
    /// 傳統構詞法。
    pub const TRADITIONAL: Self = {
        use CharSlot::{C1, C2, C3, CX};
        use WordStep::Letter;
        Self {
            order: &[
                Letter(C1, 1),
                Letter(C1, 2),
                Letter(C2, 1),
                Letter(C3, 1),
                Letter(CX, 1),
                Letter(CX, 2),
                Letter(CX, 3),
            ],
            precedence: &[
                Letter(C1, 1),
                Letter(C2, 1),
                Letter(C3, 1),
                Letter(CX, 1),
                Letter(CX, 2),
                Letter(C1, 2),
                Letter(CX, 3),
            ],
            max_len: 4,
            extra: &[],
            extra_len: 1,
            letter_precedence: None,
        }
    };
}

impl WordView<'_> {
    /// 複製成 [`WordRule`]。
    pub fn to_rule(&self) -> WordRule {
        WordRule {
            order: self.order.to_vec(),
            precedence: self.precedence.to_vec(),
            max_len: self.max_len,
            extra: self.extra.to_vec(),
            extra_len: self.extra_len,
            letter_precedence: self.letter_precedence.map(<[Step]>::to_vec),
        }
    }
}

impl Default for WordRule {
    fn default() -> Self {
        WordView::TRADITIONAL.to_rule()
    }
}

impl WordRule {
    pub fn view(&self) -> WordView<'_> {
        WordView {
            order: &self.order,
            precedence: &self.precedence,
            max_len: self.max_len,
            extra: &self.extra,
            extra_len: self.extra_len,
            letter_precedence: self.letter_precedence.as_deref(),
        }
    }

    /// 檢查構詞法自身是否成立。
    pub fn checked(self) -> Result<Self, RuleError> {
        if self.max_len == 0 {
            return Err(RuleError::ZeroCodeLen);
        }
        let mut main: Vec<WordStep> = self
            .order
            .iter()
            .filter(|step| !self.extra.contains(step))
            .copied()
            .collect();
        let mut ranked = self.precedence.clone();
        main.sort();
        ranked.sort();
        if main != ranked {
            return Err(RuleError::WordPrecedenceMismatch {
                order: word_steps_to_string(&self.order),
                precedence: word_steps_to_string(&self.precedence),
            });
        }
        Ok(self)
    }

    /// 一行寫出全部參數。
    pub fn describe(&self) -> String {
        let letters = match &self.letter_precedence {
            None => "全碼".to_string(),
            Some(steps) => steps_to_string(steps),
        };
        let mut out = format!(
            "字內取碼={letters} 取碼序={} 級別={} 最大碼長={}",
            word_steps_to_string(&self.order),
            word_steps_to_string(&self.precedence),
            self.max_len
        );
        if !self.extra.is_empty() {
            let extra = word_steps_to_string(&self.extra);
            out.push_str(&format!(" 追加碼={extra}×{}", self.extra_len));
        }
        out
    }
}

#[cfg(feature = "toml")]
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WordToml {
    order: Option<String>,
    precedence: Option<String>,
    max_len: Option<usize>,
    letter_precedence: Option<String>,
    extra: Option<String>,
    extra_len: Option<usize>,
}

#[cfg(feature = "toml")]
impl WordToml {
    /// 取碼序與級別都不寫是傳統構詞法；只寫取碼序時，級別與它相同。
    pub(crate) fn build(self) -> Result<WordRule, RuleError> {
        let default = WordRule::default();
        let order = match &self.order {
            Some(text) => parse_word_steps(text)?,
            None => default.order,
        };
        let precedence = match (&self.precedence, &self.order) {
            (Some(text), _) => parse_word_steps(text)?,
            (None, Some(_)) => order.clone(),
            (None, None) => default.precedence,
        };
        WordRule {
            order,
            precedence,
            max_len: self.max_len.unwrap_or(default.max_len),
            extra: parse_word_steps(self.extra.as_deref().unwrap_or(""))?,
            extra_len: self.extra_len.unwrap_or(default.extra_len),
            letter_precedence: self
                .letter_precedence
                .as_deref()
                .map(crate::rule::parse_steps)
                .transpose()?,
        }
        .checked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_steps_round_trip_and_reject_anything_else() {
        assert_eq!("C1L2".parse(), Ok(WordStep::Letter(CharSlot::C1, 2)));
        assert_eq!(
            "CXRXL1".parse(),
            Ok(WordStep::Root(CharSlot::CX, Step(Slot::Z, Field::A)))
        );
        for text in ["", TRADITIONAL_ORDER, "CXL1CXL2CXRXL1CXRXLX"] {
            assert_eq!(word_steps_to_string(&parse_word_steps(text).unwrap()), text);
        }
        for text in ["C5L1", "CXL0", "CXRXL3", "XXL1", "C1L1C", "x", "字C1L1"] {
            assert!(parse_word_steps(text).is_err(), "{text}");
        }
    }

    #[test]
    fn the_traditional_rule_is_spelled_the_same_both_ways() {
        let rule = WordRule::default().checked().unwrap();
        assert_eq!(word_steps_to_string(&rule.order), TRADITIONAL_ORDER);
        assert_eq!(
            word_steps_to_string(&rule.precedence),
            TRADITIONAL_PRECEDENCE
        );
    }

    #[test]
    fn short_words_fill_from_the_end() {
        assert_eq!(CharSlot::C1.char_index(2), Some(0));
        assert_eq!(CharSlot::C2.char_index(2), None);
        assert_eq!(CharSlot::CX.char_index(2), Some(1));
        assert_eq!(CharSlot::C4.char_index(5), Some(3));
        assert_eq!(CharSlot::CX.char_index(5), Some(4));
        assert_eq!(CharSlot::CX.char_index(0), None);
    }

    #[test]
    fn extra_steps_are_left_out_of_the_precedence_check() {
        let steps = |text| parse_word_steps(text).unwrap();
        let rule = WordRule {
            order: steps("C1L1CXL1CXRXLX"),
            precedence: steps("C1L1CXL1"),
            extra: steps("CXRXLX"),
            ..WordRule::default()
        };
        assert!(rule.clone().checked().is_ok());
        let missing = WordRule {
            extra: Vec::new(),
            ..rule
        };
        assert!(matches!(
            missing.checked(),
            Err(RuleError::WordPrecedenceMismatch { .. })
        ));
    }
}
