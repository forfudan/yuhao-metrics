/** 靜態重碼統計。 */
export interface StaticDuplicates {
  /** 參與統計的字符數（落在字符集內、且有編碼的）。 */
  totalChars: number
  /** 重碼字數：處在重碼組裏的**字符**個數，不是組數。 */
  duplicateCount: number
  /** 重碼組數：有多少個編碼上掛了不止一個字。 */
  duplicateGroups: number
  /** `duplicateCount / totalChars`。 */
  duplicateRate: number
  /** 不同編碼的個數。 */
  uniqueCodes: number
  /** 全部重碼字，按碼表順序。 */
  duplicateChars: string[]
}

/**
 * 動態選重的結果。
 *
 * 分子分母都給出來，是因爲此前 Python 那份返回 `duplicateMass`、TS 那份返回
 * `rate`，而兩者的差別無法從數值上看出來。
 */
export interface DynamicSelection {
  /** 需要按鍵選重的那些字符的字頻之和。 */
  duplicateMass: number
  /** 碼表內全部字符的字頻之和。 */
  totalMass: number
  /** `duplicateMass / totalMass`。 */
  rate: number
}

/** 非首選重碼字的明細。 */
export interface NonFirstDuplicate {
  character: string
  code: string
  frequency: number
  /** 該編碼上的全部字符，按候選次序。 */
  candidates: string[]
  /** 排在第幾選（首選是 1）。 */
  rank: number
}

/** 一個字的速度當量。 */
export interface CharacterEquivalent {
  character: string
  /** 選重數字已換成實際按鍵的編碼。 */
  code: string
  equivalent: number
}

/** 某一檔當量值上落了哪些碼對、佔多少頻率。 */
export interface EquivBucket {
  equivValue: number
  keyPairs: string[]
  frequencyRatio: number
}

/** 簡碼效率曲線上的一個點。 */
export interface EfficiencyPoint {
  /** 實際用上簡碼的字數。 */
  shortCodeChars: number
  /** 字頻加權平均碼長，越小越好。 */
  weightedCodeLength: number
}

/** 簡碼效率曲線。 */
export interface ShortCodeEfficiency {
  /** 按收益降序排出的簡碼字。各 N 值的字串是它的前綴。 */
  rankedCharacters: string
  points: EfficiencyPoint[]
}

/** 按收益排名的簡碼效率曲線（方案存檔的口徑）。 */
export interface RankedShortCodeEfficiency {
  /** 按收益降序的前 max(N) 個簡碼字。各 N 值的字串是它的前綴。 */
  rankedCharacters: string
  points: {
    /** 請求的 N 值本身，不是實際用上簡碼的字數。 */
    n: number
    /** 字頻加權平均碼長，越小越好。 */
    weightedCodeLength: number
  }[]
}

/** 最大候選個數。 */
export interface MaximumCandidates {
  /** 一個編碼上最多掛了幾個字。 */
  maxCandidates: number
  /** 掛滿這麼多字的全部編碼，按第一次出現的次序。 */
  codes: string[]
}

/** 分佈的緊湊形式：第一個格點、格點間距、各格點的樣本個數（空格點記 0）。 */
export interface CompactDistribution {
  起始: number
  步長: number
  個數: number[]
}

/** 連續文本當量統計。鍵名就是 yuhao-assess 方案存檔裏的鍵名。 */
export interface ContinuousStats {
  /** 有效樣本數。 */
  樣本數: number
  平均數: number
  中位數: number
  /** 90% 分位數（VaR）。 */
  九零分位數: number
  /** 不小於 VaR 的樣本的均值（CVaR）。 */
  九零條件分位數: number
  標準差: number
  最小值: number
  最大值: number
  分佈: CompactDistribution
  /** 語料長度（UTF-16 碼元）。 */
  語料字數: number
  窗口長度: number
  /** 碼表覆蓋不到的語料字數，按出現次數計。 */
  未編碼字數: number
  /** 當量表查得到的碼對佔比。 */
  碼對覆蓋率: number
}

/** 某一檔簡碼的連續文本當量。 */
export interface ShortCodeTierStats {
  /** `'25'`…`'500'` 或 `'全部'`。有效簡碼不足的數字檔不出現。 */
  tier: string
  /** 這一檔真正走簡碼的字數。 */
  shortCodeCount: number
  stats: ContinuousStats
}
