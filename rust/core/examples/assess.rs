//! 從一份碼表算出網站的六項測評，輸出與 `pnpm cli … --format json` 的 `測評結果`
//! 同形的 JSON（不含時間戳），用來與網站逐項對賬。
//!
//! ```text
//! cargo run --release -p yuhao-metrics-core --example assess -- \
//!     <碼表文件> <方案配置.json> <yuhao-assess/public> [--site-n]
//! ```
//!
//! 方案配置讀 `方案參數`（最大碼長、編碼終止指示符列表、選重鍵表）與 `碼表元數據`
//! （分隔符、第一列類型），缺省值照 CLI：分隔符 `製表符`、第一列 `字符`、選重鍵表
//! `{2: ';', 3: "'"}`。字頻、字集、當量表從網站的 `public/` 讀。
//!
//! 簡碼效率默認用 CLI 的 N 值網格；`--site-n` 換成存檔用的網站網格。
//! `--dump=<目錄>` 另把四張派生表與一級、二級簡碼表逐行寫成 `字\t碼` 的 TSV。

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use serde_json::{json, Map, Value};
use yuhao_metrics_core::charset::{CharsetData, CumulativeCharset};
use yuhao_metrics_core::duplicate::{
    dynamic_selection, dynamic_selection_from_selection_keys, maximum_candidates,
    static_duplicates, CandidateOrder,
};
use yuhao_metrics_core::equivalence::{
    short_table_up_to, weighted_equivalent, Aggregation, CodeNormalization, EquivTable,
    SelectionKeys, UnknownPair,
};
use yuhao_metrics_core::ergonomics::key_counts;
use yuhao_metrics_core::short_code::{short_code_efficiency_by_rank, CLI_N_VALUES, SITE_N_VALUES};
use yuhao_metrics_core::table_text::{
    decode_table_bytes, derive_tables, parse_code_table, DeriveOptions, FirstColumn, ParseOptions,
    Separator,
};
use yuhao_metrics_core::{CodeTable, OrderedFrequency};

/// 五個字頻，存檔裏的次序與鍵名前綴。
const FREQ_NAMES: [&str; 5] = [
    "知乎簡體字頻",
    "北語簡體字頻",
    "臺標繁體字頻",
    "古籍繁體字頻",
    "繁簡聯合字頻",
];

fn read_json(path: &Path) -> Value {
    let text =
        fs::read_to_string(path).unwrap_or_else(|e| panic!("讀不了 {}：{e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{} 不是 JSON：{e}", path.display()))
}

fn load_frequencies(public: &Path) -> Vec<OrderedFrequency> {
    let load = |file: &str| -> OrderedFrequency {
        let path = public.join("data").join(file);
        let text =
            fs::read_to_string(&path).unwrap_or_else(|e| panic!("讀不了 {}：{e}", path.display()));
        serde_json::from_str::<OrderedFrequency>(&text)
            .unwrap_or_else(|e| panic!("{} 不是字頻表：{e}", path.display()))
            .normalized()
    };
    let zhihu = load("charAbsoluteFrequencyZhihu.json");
    let sc = load("charAbsoluteFrequencySC.json");
    let tc = load("charAbsoluteFrequencyTC.json");
    let guji = load("charAbsoluteFrequencyGuji.json");
    let merged = OrderedFrequency::merge_max(&sc, &tc);
    vec![zhihu, sc, tc, guji, merged]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let site_n = args.iter().any(|a| a == "--site-n");
    let dump_dir = args.iter().find_map(|a| a.strip_prefix("--dump="));
    let positional: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let [table_path, scheme_path, public] = positional[..] else {
        eprintln!("用法：assess <碼表文件> <方案配置.json> <yuhao-assess/public> [--site-n]");
        std::process::exit(2);
    };
    let public = Path::new(public);

    let scheme = read_json(Path::new(scheme_path));
    let params = &scheme["方案參數"];
    let meta = &scheme["碼表元數據"];
    let max_code_length = params["最大碼長"].as_u64().unwrap_or(0) as usize;
    let terminators: Vec<String> = params["編碼終止指示符列表"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let selection_keys: SelectionKeys = match params["選重鍵表"].as_object() {
        Some(o) => o
            .iter()
            .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
            .collect(),
        None => [("2", ";"), ("3", "'")]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    };
    let options = ParseOptions {
        separator: Separator::from_ts_name(meta["分隔符"].as_str().unwrap_or("製表符")),
        first_column: FirstColumn::from_ts_name(meta["第一列類型"].as_str().unwrap_or("字符")),
    };

    let text = decode_table_bytes(&fs::read(table_path).expect("讀不了碼表文件"));
    let raw = parse_code_table(&text, &options).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1);
    });
    let tables = derive_tables(
        &raw,
        &DeriveOptions {
            max_code_length,
            terminators,
        },
    );
    eprintln!("碼表解析完成，共 {} 個字符", tables.full.len());

    let freqs = load_frequencies(public);
    let hashed: Vec<_> = freqs.iter().map(OrderedFrequency::to_frequency).collect();
    let charsets: CharsetData =
        serde_json::from_value(read_json(&public.join("data/charsets.json")))
            .expect("charsets.json 格式不對");
    let equiv: EquivTable =
        serde_json::from_value(read_json(&public.join("settings/equivTable.json"))["data"].clone())
            .expect("equivTable.json 格式不對");

    let mut result = Map::new();

    // 1. 靜態重碼
    let mut stat = Map::new();
    let keys = |t: &CodeTable| -> Vec<String> { t.iter().map(|e| e.character.clone()).collect() };
    let (full_keys, short_keys) = (keys(&tables.full), keys(&tables.short));
    for cs in CumulativeCharset::ALL {
        let set = |ks: &[String]| -> HashSet<String> {
            cs.filter(ks.iter().map(String::as_str), Some(&charsets))
                .into_iter()
                .map(String::from)
                .collect()
        };
        let full = static_duplicates(&tables.full, Some(&set(&full_keys)));
        let short = static_duplicates(&tables.short, Some(&set(&short_keys)));
        let theoretical = cs.theoretical_size(Some(&charsets));
        stat.insert(
            cs.name().into(),
            json!({
                "全碼重碼組數": full.duplicate_groups,
                "簡碼重碼組數": short.duplicate_groups,
                "全碼重碼字數": full.duplicate_count,
                "簡碼重碼字數": short.duplicate_count,
                "實際字符數": full.total_chars,
                "理論字符數": theoretical,
                "字集覆蓋率": if theoretical > 0 { full.total_chars as f64 / theoretical as f64 } else { 0.0 },
            }),
        );
    }
    result.insert("靜態重碼分析".into(), Value::Object(stat));

    // 2. 動態選重
    let mut dynamic = Map::new();
    for (name, f) in FREQ_NAMES.iter().zip(&hashed) {
        let prefix = name.trim_end_matches("字頻");
        dynamic.insert(
            format!("{prefix}動態選重率"),
            json!({
                "全碼": dynamic_selection(&tables.full, f, CandidateOrder::ByFrequency).rate,
                "簡碼": dynamic_selection(&tables.short, f, CandidateOrder::ByFrequency).rate,
            }),
        );
        dynamic.insert(
            format!("{prefix}動態選重率原序"),
            json!({
                "全碼": dynamic_selection_from_selection_keys(&tables.full_with_selection, f).rate,
                "簡碼": dynamic_selection_from_selection_keys(&tables.short_with_selection, f).rate,
            }),
        );
    }
    result.insert("動態選重分析".into(), Value::Object(dynamic));

    // 3. 候選個數
    let mut candidates = Map::new();
    for cs in CumulativeCharset::ALL {
        let m = maximum_candidates(&tables.full, |c| cs.contains(c, Some(&charsets)));
        candidates.insert(
            cs.name().into(),
            json!({ "最大候選個數": m.max_candidates, "編碼列表": m.codes }),
        );
    }
    candidates.insert("字符數".into(), json!(tables.full.len()));
    result.insert("候選個數分析".into(), Value::Object(candidates));

    // 4. 速度當量
    let normalization = CodeNormalization::with_selection_keys(selection_keys);
    let first = short_table_up_to(
        &tables.short_with_selection,
        &tables.full_with_selection,
        2,
        &[],
    );
    let second = short_table_up_to(
        &tables.short_with_selection,
        &tables.full_with_selection,
        3,
        &[],
    );
    if let Some(dir) = dump_dir {
        let dir = Path::new(dir);
        fs::create_dir_all(dir).expect("建不了輸出目錄");
        for (name, table) in [
            ("full", &tables.full),
            ("short", &tables.short),
            ("full_sel", &tables.full_with_selection),
            ("short_sel", &tables.short_with_selection),
            ("first", &first),
            ("second", &second),
        ] {
            let lines: String = table
                .iter()
                .map(|e| format!("{}\t{}\n", e.character, e.codes.join(" ")))
                .collect();
            fs::write(dir.join(format!("{name}.tsv")), lines).expect("寫不了 TSV");
        }
    }
    let mut speed = Map::new();
    for (name, f) in FREQ_NAMES.iter().zip(&hashed) {
        for (suffix, table) in [
            ("全碼速度當量", &tables.full_with_selection),
            ("一級簡碼速度當量", &first),
            ("二級簡碼速度當量", &second),
            ("全部簡碼速度當量", &tables.short_with_selection),
        ] {
            let value = weighted_equivalent(
                table,
                f,
                &equiv,
                Aggregation::PerPair,
                &normalization,
                UnknownPair::Skip,
            );
            speed.insert(format!("{name}{suffix}"), json!(value));
        }
    }
    result.insert("速度當量分析".into(), Value::Object(speed));

    // 5. 簡碼效率
    let ns: &[usize] = if site_n {
        &SITE_N_VALUES
    } else {
        &CLI_N_VALUES
    };
    let mut efficiency = Map::new();
    for (name, f) in FREQ_NAMES.iter().zip(&freqs) {
        let r = short_code_efficiency_by_rank(
            f,
            &tables.short_with_selection,
            &tables.full_with_selection,
            max_code_length,
            ns,
        );
        let points: Vec<Value> = r
            .points
            .iter()
            .map(|p| json!({ "最有效率的簡碼個數": p.n, "字頻加權碼長": p.weighted_code_length }))
            .collect();
        efficiency.insert(
            format!("{name}下之簡碼效率"),
            json!({ "完整字符字符串": r.ranked_characters, "N值結果": points }),
        );
    }
    result.insert("簡碼效率分析".into(), Value::Object(efficiency));

    // 6. 鍵位熱力（北語簡體字頻）
    let counts =
        |t: &CodeTable| -> HashMap<String, f64> { key_counts(t, &hashed[1], &normalization) };
    result.insert(
        "鍵位熱力".into(),
        json!({
            "全碼": counts(&tables.full_with_selection),
            "簡碼": counts(&tables.short_with_selection),
        }),
    );

    println!(
        "{}",
        serde_json::to_string_pretty(&Value::Object(result)).unwrap()
    );
}
