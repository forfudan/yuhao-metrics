# @forfudan/yuhao-metrics

中文輸入法方案的評分庫：重碼、選重、速度當量、連續文本當量、簡碼效率、人機工程。

輸入只有碼表和字頻，不涉及字根與拆分，所以五筆、倉頡、虎碼、宇浩都一樣算。

倉裏另有一個獨立的 Rust 庫 [`yuhao-encode`](rust/encode)，管評分的上一步：由拆分、字根碼和規則
算出編碼。評分不依賴它。

## 結構

算法用 Rust 寫，TypeScript 和 Python 都是它的綁定。

```raw
rust/
├── core/    yuhao-metrics-core   評分的算法，不依賴 wasm-bindgen 和 pyo3
├── encode/  yuhao-encode         形碼取碼：單字與詞語，沒有依賴
├── wasm/    yuhao-metrics        wasm-bindgen 綁定 → wasm/、wasm-node/
└── py/      yuhao-metrics-py     PyO3 綁定         → import yuhao_metrics
ts/                               TypeScript 包裝：序列化與命名轉換
```

## 安裝

```bash
pnpm add @forfudan/yuhao-metrics
```

Python：`cd rust/py && maturin develop --release`，之後 `import yuhao_metrics`。

## 用法

```typescript
import {
  calculateStaticDuplicates,
  calculateDynamicSelection,
  calculateWeightedEquivalent,
  loadCharFrequencies,
} from '@forfudan/yuhao-metrics'

const frequencies = await loadCharFrequencies() // 會聯網；也可以自己準備字頻

const codeTable = new Map([
  ['的', 'dwke'],
  ['得', 'dwkf'],
])

const dup = await calculateStaticDuplicates(codeTable)
console.log(dup.duplicateCount, dup.duplicateGroups, dup.duplicateRate)

const dyn = await calculateDynamicSelection(codeTable, frequencies.zhihu)
console.log(dyn.rate)

// 當量表由調用方提供：鍵是相鄰的兩個按鍵，值是相對耗時（約 1.0 到 2.1）
const equiv = await calculateWeightedEquivalent(codeTable, frequencies.sc, {
  dw: 1.0,
  wk: 1.5,
  ke: 1.4,
  kf: 1.3,
})
```

從碼表文件開始：

```typescript
import { parseCodeTable, deriveTables } from '@forfudan/yuhao-metrics'

const rows = await parseCodeTable(text, '製表符', '字符')
const { full, short, fullWithSelection, shortWithSelection } = await deriveTables(rows, 4)
```

Python：

```python
import yuhao_metrics as ym

table = dict(zip(df["char"], df["code"]))
freq = dict(zip(df["char"], df["freq"]))

ym.dynamic_selection(table, freq)["rate"]
ym.weighted_equivalent(table, freq, equiv_table, pad_to=4)
ym.ergo_score(table, freq, "zigen")
```

## 取碼

`yuhao-encode` 把一個方案的取碼規則寫成幾個參數。例如「首、二、三、末根的大碼，再取末根小碼，
最多四碼」：

```rust
use yuhao_encode::{encode_roots, parse_steps, RootCode, Rule};

let rule = Rule::new(parse_steps("AaBaCaZaZz")?, 4)?;
let roots = [RootCode::parse("cm"), RootCode::parse("kd")];
assert_eq!(encode_roots(&roots, rule.view()), "ckd");
```

詞語用 `encode_word`，構詞法同樣是參數。規則也可以從 TOML 讀（`toml` feature）。完整的記法見
[`rule.rs`](rust/encode/src/rule.rs) 與 [`word.rs`](rust/encode/src/word.rs)。Cargo 可以直接用本倉的
標籤：

```toml
yuhao-encode = { git = "https://github.com/forfudan/yuhao-metrics", tag = "encode-v0.1.0" }
```

## 函數

| 指標 | TypeScript |
| --- | --- |
| 靜態重碼 | `calculateStaticDuplicates` |
| 動態選重率 | `calculateDynamicSelection`、`calculateDynamicSelectionFromSelectionKeys`、`calculateNonFirstDuplicates` |
| 候選個數 | `calculateMaximumCandidates` |
| 速度當量 | `calculateWeightedEquivalent`、`calculateCodeEquivalent`、`calculateCharacterEquivalents`、`calculatePairFrequencies`、`calculateEquivalentDistribution` |
| 連續文本當量 | `cleanCorpus`、`calculateContinuousEquivalent`、`calculateShortCodeTierEquivalents` |
| 簡碼效率 | `calculateShortCodeEfficiency`、`calculateShortCodeEfficiencyByRank` |
| 人機工程 | `calculateKeyCounts`、`calculateErgoScore`、`calculateSingleHandMass` |
| 碼表 | `parseCodeTable`、`deriveTables`、`shortTableUpTo`、`replaceSelectionKey` |
| 字集 | `getCJKBlocks`、`getCumulativeBlockOrder`、`isInCharset`、`filterByCharset` |

Python 綁定目前只有其中一部分。

## 注意

- 動態選重率有兩種算法：`byFrequency` 按字頻重排候選，`asListed` 照碼表列出的次序。
  後者依賴碼表次序，所以 TypeScript 用 `Map`；Python 要傳 `list[tuple]`，不能傳 `dict`。
- 動態選重返回 `{ duplicateMass, totalMass, rate }`。`calculateSingleHandMass` 只返回質量，
  字頻歸一化時它就是比例。
- 速度當量有兩種聚合方式。`perCharacter`（默認）先把一個字的碼對取均值，再按字頻加權；
  `perPair` 把全表碼對放在一起按出現頻率取均值。碼長不齊時，兩者的結果不同。
- 當量表查不到的碼對由 `unknown` 決定：`'zero'`（默認）計 0 並佔分母，`'skip'` 跳過，
  `'hand'` 按左右手估算。

## 開發

```bash
pnpm build                  # wasm ×2 → tsc → vite
pnpm test                   # vitest（離線）
pnpm run test:rust          # cargo test
pnpm run lint               # eslint
pnpm run test:integration   # 需要聯網
```

發佈由 `.github/workflows/publish.yml` 完成：改 `package.json` 與 `rust/Cargo.toml` 的版本號，
推一個同名的 `v*` 標籤。

## 授權

Apache-2.0
