//! # yuhao-metrics-core
//!
//! 中文輸入法方案的評分核心：重碼 · 當量 · 選重 · 人機工程 · 簡碼效率。
//!
//! 與方案無關：輸入只有碼表和字頻，不涉及字根與拆分，五筆、倉頡、虎碼都一樣算。
//!
//! 本 crate 不依賴 `wasm_bindgen` 和 `pyo3`，可以直接 `cargo test`。wasm 與 Python 綁定
//! 在相鄰的兩個 crate 裏，只做序列化。
//!
//! 同一個指標有多種算法時用參數區分，見 [`duplicate::CandidateOrder`]、
//! [`equivalence::Aggregation`]、[`equivalence::UnknownPair`]。

pub mod charset;
pub mod code_table;
pub mod continuous;
pub mod duplicate;
pub mod equivalence;
pub mod ergonomics;
pub mod frequency;
mod js;
pub mod short_code;
pub mod table_text;

pub use code_table::{CodeTable, Entry, Frequency};
pub use frequency::OrderedFrequency;
