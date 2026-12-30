//! # yuhao-encode
//!
//! 形碼的取碼：拆分 ＋ 字根碼 ＋ 規則 → 單字編碼與詞語編碼。
//!
//! 一個方案的規則是幾個參數，不是一段程序，所以宇浩系列各方案、徐碼、鄭碼這類「每字
//! 取首二三末根」的方案都能描述。本 crate 不帶字根表與拆分表，由調用方提供。
//!
//! ```
//! use yuhao_encode::{encode_roots, parse_steps, RootCode, Rule};
//!
//! // 首、二、三、末根的大碼，再取末根小碼，最多四碼。
//! let rule = Rule::new(parse_steps("AaBaCaZaZz").unwrap(), 4).unwrap();
//! let roots = [RootCode::parse("cm"), RootCode::parse("kd")];
//! assert_eq!(encode_roots(&roots, rule.view()), "ckd");
//! ```

mod encode;
mod root;
mod rule;
mod word;

pub use encode::{encode_roots, encode_steps, encode_word, used_roots, CodeStep};
pub use root::{Field, RootCode, SHAPES};
pub use rule::{
    parse_steps, slot_roots, steps_to_string, survive, survive_indices, survive_into, Pad, Rule,
    RuleError, RuleView, Slot, Step, Substitute, ThirdSlot,
};
pub use word::{
    parse_word_steps, word_steps_to_string, CharSlot, WordRule, WordStep, WordView,
    TRADITIONAL_ORDER, TRADITIONAL_PRECEDENCE,
};
