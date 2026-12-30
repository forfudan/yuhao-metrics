/**
 * 連續文本當量：成段文本下的擊鍵速度分佈，用蒙特卡洛抽樣估計。
 */

import type { CharFrequency, CodeTable, EquivTable, SelectionKeys } from '../types/code-table.js'
import type { ContinuousStats, ShortCodeTierStats } from '../types/stats.js'
import { getWasmModule, serializeCodeTable } from '../wasm.js'

export interface SamplingOptions {
  /** 窗口長度（UTF-16 碼元），默認 100。 */
  window?: number
  /** 抽樣次數，默認 20000。 */
  samples?: number
  /** 隨機種子，默認 20260801。同一個種子每次結果相同。 */
  seed?: number
  /** 把編碼末尾的選重數字換成方案實際用的鍵。 */
  selectionKeys?: SelectionKeys
}

function sampling(options: SamplingOptions) {
  return {
    keys: options.selectionKeys ? JSON.stringify(options.selectionKeys) : undefined,
    window: options.window ?? 100,
    samples: options.samples ?? 20000,
    seed: options.seed ?? 20260801,
  }
}

/** 清洗語料：只保留漢字與「，。」。 */
export async function cleanCorpus(raw: string): Promise<string> {
  return (await getWasmModule()).clean_corpus(raw)
}

/**
 * 一張碼表的連續文本當量。
 *
 * `corpus` 是 `cleanCorpus` 清洗過的語料；`codeTable` 帶選重鍵，每字只取首選編碼。
 * 語料不足一個窗口、或沒有一個窗口查得到碼對時拋錯。
 */
export async function calculateContinuousEquivalent(
  corpus: string,
  codeTable: CodeTable,
  equivTable: EquivTable,
  options: SamplingOptions = {}
): Promise<ContinuousStats> {
  const wasm = await getWasmModule()
  const { keys, window, samples, seed } = sampling(options)
  return wasm.continuous_equivalent(
    corpus,
    serializeCodeTable(codeTable),
    JSON.stringify(equivTable),
    keys,
    window,
    samples,
    seed
  ) as ContinuousStats
}

/**
 * 一個字頻下各簡碼檔的連續文本當量：收益最高的前 25、50…500 個字走簡碼，其餘走
 * 全碼，最後一檔是全部有效簡碼。每一檔用同一個種子。
 */
export async function calculateShortCodeTierEquivalents(
  corpus: string,
  fullWithSelection: CodeTable,
  shortWithSelection: CodeTable,
  charFrequency: CharFrequency,
  maxCodeLength: number,
  equivTable: EquivTable,
  options: SamplingOptions = {}
): Promise<ShortCodeTierStats[]> {
  const wasm = await getWasmModule()
  const { keys, window, samples, seed } = sampling(options)
  const raw = wasm.short_code_tier_equivalents(
    corpus,
    serializeCodeTable(fullWithSelection),
    serializeCodeTable(shortWithSelection),
    JSON.stringify(charFrequency),
    maxCodeLength,
    JSON.stringify(equivTable),
    keys,
    window,
    samples,
    seed
  ) as any[]
  return raw.map(t => ({ tier: t.tier, shortCodeCount: t.short_code_count, stats: t.stats }))
}
