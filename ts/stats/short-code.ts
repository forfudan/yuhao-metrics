/**
 * 簡碼效率 —— 挑多少個字配簡碼，平均碼長能降到多少。
 */

import type { CharFrequency, CodeTable } from '../types/code-table.js'
import type { RankedShortCodeEfficiency, ShortCodeEfficiency } from '../types/stats.js'
import { getWasmModule, serializeCodeTable } from '../wasm.js'

/**
 * 計算簡碼效率曲線。
 *
 * `shortCodes` / `fullCodes` 都應當已經帶上選重鍵——碼長算的是實際擊鍵數。
 * 收益 = 字頻 ×（全碼長 − 簡碼長），按收益降序取前 N 個配簡碼。
 */
export async function calculateShortCodeEfficiency(
  charFrequency: CharFrequency,
  shortCodes: Map<string, string> | Record<string, string>,
  fullCodes: Map<string, string> | Record<string, string>,
  maxCodeLength: number,
  ns: number[]
): Promise<ShortCodeEfficiency> {
  const wasm = await getWasmModule()
  const asObject = (m: Map<string, string> | Record<string, string>) =>
    m instanceof Map ? Object.fromEntries(m) : m

  const raw: any = wasm.short_code_efficiency(
    JSON.stringify(charFrequency),
    JSON.stringify(asObject(shortCodes)),
    JSON.stringify(asObject(fullCodes)),
    maxCodeLength,
    JSON.stringify(ns)
  )
  return {
    rankedCharacters: raw.ranked_characters,
    points: raw.points.map((p: any) => ({
      shortCodeChars: p.short_code_chars,
      weightedCodeLength: p.weighted_code_length,
    })),
  }
}

/**
 * 計算簡碼效率曲線，與 yuhao-assess 的方案存檔逐位元一致。
 *
 * 與 `calculateShortCodeEfficiency` 的差別：
 *
 * - 收益並列時照字頻表的鍵序排，不按字符排。
 * - 加權碼長除以總字頻，字頻不必歸一化。
 * - 每個點記的是請求的 N，不是實際用上簡碼的字數。
 *
 * 一字多碼時，簡碼取最短的，全碼取最長的。
 */
export async function calculateShortCodeEfficiencyByRank(
  charFrequency: CharFrequency,
  shortWithSelection: CodeTable,
  fullWithSelection: CodeTable,
  maxCodeLength: number,
  ns: readonly number[]
): Promise<RankedShortCodeEfficiency> {
  const wasm = await getWasmModule()
  const raw: any = wasm.short_code_efficiency_by_rank(
    JSON.stringify(charFrequency),
    serializeCodeTable(shortWithSelection),
    serializeCodeTable(fullWithSelection),
    maxCodeLength,
    JSON.stringify(ns)
  )
  return {
    rankedCharacters: raw.ranked_characters,
    points: raw.points.map((p: any) => ({
      n: p.n,
      weightedCodeLength: p.weighted_code_length,
    })),
  }
}
