//! 拿一份真碼表（五筆 86）走一遍網站的六項測評，釘住網站 CLI 算出的數。
//!
//! 期望值取自 `yuhao-assess` 的 `pnpm cli wubi-86.txt --format json`（分隔符 `空格`、
//! 第一列 `字符`、最大碼長 4、無終止指示符、選重鍵表 `{2: ';', 3: "'"}`），浮點數
//! 逐位元相等。要的兩份數據都不在這個倉裏：
//!
//! - 碼表：`yuhao-assess-data/tables/wubi-86.txt`（環境變量 `YUHAO_ASSESS_DATA` 指
//!   `yuhao-assess-data` 的根，缺省找兄弟目錄）；
//! - 字頻、字集、當量表：`yuhao-assess/public`（`YUHAO_ASSESS_PUBLIC`，缺省找兄弟目錄）。
//!
//! 缺任何一份就跳過，並直接寫到 stderr 說明跳過了什麼——不經 `eprintln!`，因為
//! libtest 會吞掉通過的測試的 `eprintln!`，那樣「驗過了」和「沒東西可驗」看起來
//! 一模一樣。

use std::collections::HashSet;
use std::io::Write;
use std::path::PathBuf;

use yuhao_metrics_core::charset::{CharsetData, CumulativeCharset};
use yuhao_metrics_core::duplicate::{
    dynamic_selection, dynamic_selection_from_selection_keys, maximum_candidates,
    static_duplicates, CandidateOrder,
};
use yuhao_metrics_core::equivalence::{
    short_table_up_to, weighted_equivalent, Aggregation, CodeNormalization, EquivTable,
    SelectionKeys, UnknownPair,
};
use yuhao_metrics_core::short_code::{short_code_efficiency_by_rank, CLI_N_VALUES};
use yuhao_metrics_core::table_text::{
    decode_table_bytes, derive_tables, parse_code_table, DeriveOptions, FirstColumn, ParseOptions,
    Separator,
};
use yuhao_metrics_core::{CodeTable, OrderedFrequency};

fn locate(env: &str, sibling: &str, inner: &str) -> Option<PathBuf> {
    let root = std::env::var_os(env).map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .join(sibling)
    });
    let path = root.join(inner);
    path.exists().then_some(path)
}

fn skip(reason: &str) {
    let _ = writeln!(
        std::io::stderr(),
        "\n[website_parity] 跳過：{reason}——這一條什麼都沒驗。\n"
    );
}

fn read_json<T: serde::de::DeserializeOwned>(path: PathBuf) -> T {
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

fn first_rows(table: &CodeTable, n: usize) -> Vec<(String, String)> {
    table
        .iter()
        .take(n)
        .map(|e| (e.character.clone(), e.codes[0].clone()))
        .collect()
}

fn rows(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(c, k)| (c.to_string(), k.to_string()))
        .collect()
}

#[test]
fn wubi_86_reproduces_the_website_cli() {
    let Some(table_path) = locate(
        "YUHAO_ASSESS_DATA",
        "yuhao-assess-data",
        "tables/wubi-86.txt",
    ) else {
        skip("找不到 yuhao-assess-data/tables/wubi-86.txt");
        return;
    };
    let Some(public) = locate("YUHAO_ASSESS_PUBLIC", "yuhao-assess/public", "") else {
        skip("找不到 yuhao-assess/public");
        return;
    };
    if !public.join("data/charAbsoluteFrequencySC.json").exists() {
        skip("yuhao-assess/public/data 裏沒有字頻表（要先 pnpm run fetch）");
        return;
    }

    // 解析與四張派生表
    let text = decode_table_bytes(&std::fs::read(&table_path).unwrap());
    let raw = parse_code_table(
        &text,
        &ParseOptions {
            separator: Separator::Space,
            first_column: FirstColumn::Character,
        },
    )
    .unwrap();
    let t = derive_tables(
        &raw,
        &DeriveOptions {
            max_code_length: 4,
            terminators: vec![],
        },
    );
    assert_eq!(t.full.len(), 70202);
    assert_eq!(t.short.len(), 70202);
    // 「先刪再插」：全碼表第一行不是碼表的第一行，而是之後再沒遇到更長編碼的字。
    assert_eq!(
        first_rows(&t.full, 3),
        rows(&[("𦬀", "aab"), ("匞", "aad"), ("式", "aad")])
    );
    assert_eq!(
        first_rows(&t.full_with_selection, 3),
        rows(&[("𦬀", "aab_"), ("匞", "aad_"), ("式", "aad2")])
    );
    assert_eq!(
        first_rows(&t.short_with_selection, 3),
        rows(&[("工", "a_"), ("了", "b_"), ("以", "c_")])
    );
    assert_eq!(t.full_with_selection.primary_code("尢"), Some("zzpp38"));
    assert_eq!(t.full_with_selection.primary_code("的"), Some("rqyy2"));

    let charsets: CharsetData = read_json(public.join("data/charsets.json"));
    let equiv: EquivTable = {
        let v: serde_json::Value = read_json(public.join("settings/equivTable.json"));
        serde_json::from_value(v["data"].clone()).unwrap()
    };
    let beiyu: OrderedFrequency =
        read_json::<OrderedFrequency>(public.join("data/charAbsoluteFrequencySC.json"))
            .normalized();
    let beiyu_hashed = beiyu.to_frequency();

    // 候選個數
    let cjk = maximum_candidates(&t.full, |c| {
        CumulativeCharset::CjkBasic.contains(c, Some(&charsets))
    });
    assert_eq!(
        (cjk.max_candidates, cjk.codes),
        (21, vec!["zzpp".to_string()])
    );

    // 靜態重碼（通用規範）
    let tonggui = CumulativeCharset::Tonggui;
    let set = |table: &CodeTable| -> HashSet<String> {
        tonggui
            .filter(table.iter().map(|e| e.character.as_str()), Some(&charsets))
            .into_iter()
            .map(String::from)
            .collect()
    };
    let full = static_duplicates(&t.full, Some(&set(&t.full)));
    let short = static_duplicates(&t.short, Some(&set(&t.short)));
    assert_eq!(
        (
            full.duplicate_count,
            full.duplicate_groups,
            full.total_chars
        ),
        (785, 384, 7942)
    );
    assert_eq!((short.duplicate_count, short.duplicate_groups), (407, 198));
    assert_eq!(tonggui.theoretical_size(Some(&charsets)), 8105);

    // 動態選重（北語）
    assert_eq!(
        dynamic_selection(&t.full, &beiyu_hashed, CandidateOrder::ByFrequency).rate,
        0.003417813394206839
    );
    assert_eq!(
        dynamic_selection_from_selection_keys(&t.full_with_selection, &beiyu_hashed).rate,
        0.19799299411739726
    );

    // 速度當量（北語）：全碼、一級簡碼、二級簡碼
    let keys: SelectionKeys = [("2", ";"), ("3", "'")]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    let norm = CodeNormalization::with_selection_keys(keys);
    let speed = |table: &CodeTable| {
        weighted_equivalent(
            table,
            &beiyu_hashed,
            &equiv,
            Aggregation::PerPair,
            &norm,
            UnknownPair::Skip,
        )
    };
    let first = short_table_up_to(&t.short_with_selection, &t.full_with_selection, 2, &[]);
    let second = short_table_up_to(&t.short_with_selection, &t.full_with_selection, 3, &[]);
    assert_eq!(speed(&t.full_with_selection), 1.3622018126034918);
    assert_eq!(speed(&first), 1.358715045919006);
    assert_eq!(speed(&second), 1.3557560441043097);

    // 簡碼效率（北語，CLI 的 N 值網格）
    let eff = short_code_efficiency_by_rank(
        &beiyu,
        &t.short_with_selection,
        &t.full_with_selection,
        4,
        &CLI_N_VALUES,
    );
    assert!(eff
        .ranked_characters
        .starts_with("的一了是不我在人有这说上到地他要中来个为"));
    assert_eq!(eff.ranked_characters.chars().count(), 630);
    assert_eq!(eff.points[0].n, 100);
    assert_eq!(eff.points[0].weighted_code_length, 3.45232679479518);
    assert_eq!(eff.points[4].n, 500);
    assert_eq!(eff.points[4].weighted_code_length, 3.2992626842778243);
}
