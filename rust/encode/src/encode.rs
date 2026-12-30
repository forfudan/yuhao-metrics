//! 取碼：字根碼 ＋ 規則 → 編碼。

use crate::root::RootCode;
use crate::rule::{homing, slot_roots, survive, survive_indices, RuleView, Step};
use crate::word::{CharSlot, WordStep};

/// 一個字的字根碼，按規則放進槽位之後的樣子。
struct Slotted<'a> {
    roots: &'a [RootCode],
    slots: [Option<usize>; 4],
    rule: RuleView<'a>,
}

impl<'a> Slotted<'a> {
    fn new(roots: &'a [RootCode], rule: RuleView<'a>) -> Self {
        Self {
            roots,
            slots: slot_roots(roots.len(), rule.third),
            rule,
        }
    }

    /// 這一步取得出的字母；槽位空着或沒有這一段時是 `None`。
    fn letter(&self, step: Step) -> Option<u8> {
        let byte = self.roots[self.slots[step.0.index()]?].field(step.1);
        (byte != 0).then(|| self.rule.substitute(step.1, byte))
    }
}

/// 編碼裏的一碼。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodeStep {
    pub letter: u8,
    pub step: Step,
    /// 來自第幾個字根。
    pub root: usize,
    /// 是不是回頭碼，見 [`Rule::homing`](crate::Rule::homing)。
    pub homing: bool,
}

/// 一個字的編碼，逐碼帶出處。不補碼。
pub fn encode_steps(roots: &[RootCode], rule: RuleView<'_>) -> Vec<CodeStep> {
    let slotted = Slotted::new(roots, rule);
    let kept = survive_indices(rule.order, rule.precedence, rule.max_len, |step| {
        slotted.letter(step).is_some()
    });
    let homing = homing(rule.order);
    kept.into_iter()
        .filter_map(|i| {
            let step = rule.order[i];
            Some(CodeStep {
                letter: slotted.letter(step)?,
                step,
                root: slotted.slots[step.0.index()]?,
                homing: homing[i],
            })
        })
        .collect()
}

/// 一個字的編碼。大小寫照字根碼。補碼要知道是哪個字，由調用方接着做，見
/// [`Rule::pad_code`](crate::Rule::pad_code)。
pub fn encode_roots(roots: &[RootCode], rule: RuleView<'_>) -> String {
    let slotted = Slotted::new(roots, rule);
    survive(rule.order, rule.precedence, rule.max_len, |step| {
        slotted.letter(step).is_some()
    })
    .into_iter()
    .filter_map(|step| slotted.letter(step))
    .map(char::from)
    .collect()
}

/// 進了編碼的是第幾個字根，按槽位次序。
pub fn used_roots(roots: &[RootCode], rule: RuleView<'_>) -> Vec<usize> {
    let slotted = Slotted::new(roots, rule);
    let mut kept = survive(rule.order, rule.precedence, rule.max_len, |step| {
        slotted.letter(step).is_some()
    });
    kept.sort();
    kept.dedup_by_key(|step| step.0);
    kept.into_iter()
        .filter_map(|step| slotted.slots[step.0.index()])
        .collect()
}

/// 一個詞的編碼，`chars` 是各字的字根碼。單字等同 [`encode_roots`]，空的詞得到空串。
pub fn encode_word<C: AsRef<[RootCode]>>(chars: &[C], rule: RuleView<'_>) -> String {
    if let [only] = chars {
        return encode_roots(only.as_ref(), rule);
    }
    let word = rule.word;
    let slotted = CharSlot::ALL.map(|slot| {
        let i = slot.char_index(chars.len())?;
        Some(Slotted::new(chars[i].as_ref(), rule))
    });
    let letter_of = |slot: CharSlot, step: Step| {
        let letter = slotted[slot.index()].as_ref()?.letter(step)?;
        usable(rule, slot, letter).then_some(letter)
    };
    // 某字槽位要 `quota` 個字母時，依次交出哪幾步。
    let offer = |slot: CharSlot, quota: usize| -> Vec<Step> {
        let Some(chars) = &slotted[slot.index()] else {
            return Vec::new();
        };
        match word.letter_precedence {
            None => {
                let mut steps = survive(rule.order, rule.precedence, rule.max_len, |step| {
                    chars.letter(step).is_some()
                });
                steps.retain(|step| letter_of(slot, *step).is_some());
                steps
            }
            Some(precedence) => survive(rule.order, precedence, quota, |step| {
                letter_of(slot, step).is_some()
            }),
        }
    };
    let resolve = |w: &WordStep, offers: &[Vec<Step>; 5]| -> Option<(CharSlot, Step)> {
        let slot = w.slot();
        let step = match *w {
            WordStep::Letter(_, n) => *offers[slot.index()].get(n - 1)?,
            WordStep::Root(_, step) => step,
        };
        letter_of(slot, step)?;
        Some((slot, step))
    };

    // 主碼：按取碼序收集，同一個字母不取兩次，太長時按級別丟。
    let offers = CharSlot::ALL.map(|slot| offer(slot, usize::MAX));
    let mut kept: Vec<WordStep> = Vec::with_capacity(word.order.len());
    let mut taken: Vec<(CharSlot, Step)> = Vec::with_capacity(word.order.len());
    for w in word.order.iter().filter(|w| !word.extra.contains(w)) {
        if let Some(at) = resolve(w, &offers).filter(|at| !taken.contains(at)) {
            taken.push(at);
            kept.push(*w);
        }
    }
    for w in word.precedence.iter().rev() {
        if kept.len() <= word.max_len {
            break;
        }
        kept.retain(|k| k != w);
    }

    // 每個字要幾個字母到這裏纔確定；有字內級別表時，交哪幾個要重新算。
    let offers = if word.letter_precedence.is_some() {
        CharSlot::ALL.map(|slot| {
            let quota = kept
                .iter()
                .filter(|w| matches!(w, WordStep::Letter(s, _) if *s == slot))
                .count();
            offer(slot, quota)
        })
    } else {
        offers
    };

    // 追加碼：避開主碼已經取過的字母。
    let mut taken: Vec<(CharSlot, Step)> =
        kept.iter().filter_map(|w| resolve(w, &offers)).collect();
    let limit = kept.len() + word.extra_len;
    for w in word.extra {
        if kept.len() == limit {
            break;
        }
        if let Some(at) = resolve(w, &offers).filter(|at| !taken.contains(at)) {
            taken.push(at);
            kept.push(*w);
        }
    }

    word.order
        .iter()
        .filter(|w| kept.contains(w))
        .filter_map(|w| {
            let (slot, step) = resolve(w, &offers)?;
            letter_of(slot, step).map(char::from)
        })
        .collect()
}

/// 除了末字，都不取自分割字母。
fn usable(rule: RuleView<'_>, slot: CharSlot, letter: u8) -> bool {
    slot.is_final() || !rule.terminators.contains(char::from(letter))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rule::{parse_steps, steps_to_string, Rule};
    use crate::word::{parse_word_steps, WordRule};

    // 字根碼：木 ss、一 fi、口 kd、日 rr、竹 ysu、干 lga。
    const MU: &str = "ss";
    const YI: &str = "fi";
    const KOU: &str = "kd";
    const RI: &str = "rr";
    const ZHU: &str = "ysu";
    const GAN: &str = "lga";

    fn roots(codes: &[&str]) -> Vec<RootCode> {
        codes.iter().map(|c| RootCode::parse(c)).collect()
    }

    fn rule(order: &str, precedence: &str, max_len: usize) -> Rule {
        Rule {
            precedence: parse_steps(precedence).unwrap(),
            ..Rule::new(parse_steps(order).unwrap(), max_len).unwrap()
        }
        .checked()
        .unwrap()
    }

    /// 獨根字重複小碼，兩根字回頭補首根小碼。
    fn repeating() -> Rule {
        rule("AaBaCaZaZzZzAz", "AaBaCaZaZzAzZz", 4)
    }

    /// 兩碼、三碼字根並存，有自分割字母，詞語另補一碼。
    fn extended() -> Rule {
        let steps = |text| parse_word_steps(text).unwrap();
        Rule {
            terminators: "aeiou".into(),
            word: WordRule {
                order: steps("C1L1C1L2C2L1C3L1C4L1CXL1CXL2CXL3CXRXL1CXRXL2CXRXLX"),
                extra: steps("C4L1CXRXL1CXRXL2CXRXLX"),
                ..WordRule::default()
            }
            .checked()
            .unwrap(),
            ..rule("AaAbBaCaZaZbZz", "AaAbBaCaZaZbZz", 5)
        }
    }

    /// 詞語優先取各根的大碼。
    fn initials_first() -> Rule {
        Rule {
            terminators: "aeiou".into(),
            word: WordRule {
                letter_precedence: Some(parse_steps("AaBaCaZaZbZzAb").unwrap()),
                ..WordRule::default()
            },
            ..rule("AaAbBaCaZaZbZz", "AaAbBaZaCaZbZz", 4)
        }
    }

    fn encode(rule: &Rule, codes: &[&str]) -> String {
        encode_roots(&roots(codes), rule.view())
    }

    fn word(rule: &Rule, chars: &[&[&str]]) -> String {
        let chars: Vec<_> = chars.iter().map(|c| roots(c)).collect();
        encode_word(&chars, rule.view())
    }

    #[test]
    fn one_to_five_roots() {
        let r = repeating();
        assert_eq!(encode(&r, &[]), "");
        assert_eq!(encode(&r, &[KOU]), "kdd");
        assert_eq!(encode(&r, &[MU, KOU]), "skds");
        assert_eq!(encode(&r, &[MU, YI, KOU]), "sfkd");
        assert_eq!(encode(&r, &[MU, YI, KOU, RI]), "sfkr");
        assert_eq!(encode(&r, &[MU, YI, KOU, MU, RI]), "sfkr");
        assert_eq!(encode(&extended(), &[ZHU, GAN]), "yslga");
    }

    #[test]
    fn a_longer_limit_brings_dropped_letters_back() {
        let r = repeating();
        assert_eq!(encode(&r.with_max_len(5), &[MU, YI, KOU]), "sfkds");
    }

    #[test]
    fn every_letter_knows_where_it_came_from() {
        let r = repeating();
        let steps = encode_steps(&roots(&[MU, KOU]), r.view());
        let spelled: String = steps.iter().map(|s| char::from(s.letter)).collect();
        assert_eq!(spelled, "skds");
        assert_eq!(
            steps_to_string(&steps.iter().map(|s| s.step).collect::<Vec<_>>()),
            "AaZaZzAz"
        );
        assert_eq!(
            steps.iter().map(|s| s.root).collect::<Vec<_>>(),
            [0, 1, 1, 0]
        );
        assert_eq!(
            steps.iter().map(|s| s.homing).collect::<Vec<_>>(),
            [false, false, false, true]
        );
    }

    #[test]
    fn used_roots_skip_the_ones_that_left_no_letter() {
        let r = repeating();
        assert_eq!(
            used_roots(&roots(&[MU, YI, KOU, MU, RI]), r.view()),
            [0, 1, 2, 4]
        );
        let r = initials_first();
        assert_eq!(used_roots(&roots(&[ZHU, MU, YI, GAN]), r.view()), [0, 1, 3]);
    }

    #[test]
    fn substitutes_apply_to_one_field_only() {
        use crate::root::Field;
        use crate::rule::Substitute;
        let r = Rule {
            substitute: vec![Substitute {
                field: Field::B,
                from: 'z',
                to: 'v',
            }],
            ..rule("AaAbZaZbZz", "AaAbZaZbZz", 5)
        };
        assert_eq!(encode(&r, &["yzi", "xzz"]), "yvxvz");
    }

    #[test]
    fn traditional_words() {
        let r = repeating();
        assert_eq!(word(&r, &[]), "");
        assert_eq!(word(&r, &[&[KOU]]), "kdd");
        assert_eq!(word(&r, &[&[KOU], &[YI]]), "kdfi");
        assert_eq!(word(&r, &[&[MU], &[YI], &[KOU]]), "sfkd");
        assert_eq!(word(&r, &[&[MU], &[YI], &[KOU], &[RI]]), "sfkr");
        assert_eq!(word(&r, &[&[MU], &[YI], &[KOU], &[RI], &[MU]]), "sfks");
    }

    #[test]
    fn only_the_last_character_gives_a_terminator() {
        assert_eq!(word(&initials_first(), &[&[YI], &[YI]]), "ffi");
    }

    #[test]
    fn letter_precedence_changes_what_a_character_gives() {
        let chars: [&[&str]; 2] = [&[ZHU, GAN], &[MU]];
        assert_eq!(word(&initials_first(), &chars), "ylss");
        assert_eq!(word(&extended(), &chars), "ysss");
    }

    #[test]
    fn an_extra_letter_comes_from_the_last_root() {
        let chars: [&[&str]; 4] = [&[ZHU, GAN], &[MU], &[KOU], &[ZHU, GAN]];
        assert_eq!(word(&extended(), &chars), "yskyl");
    }

    #[test]
    fn an_extra_letter_keeps_its_place_in_the_order() {
        let chars: [&[&str]; 5] = [&[ZHU, GAN], &[MU], &[KOU], &[RI], &[YI]];
        assert_eq!(word(&extended(), &chars), "yskrf");
    }

    #[test]
    fn no_letter_left_means_no_extra_letter() {
        let chars: [&[&str]; 3] = [&[ZHU, GAN], &[MU], &[KOU]];
        assert_eq!(word(&extended(), &chars), "yskd");
    }

    #[test]
    fn characters_without_roots_give_nothing() {
        assert_eq!(word(&repeating(), &[&[], &[KOU]]), "kd");
    }
}
