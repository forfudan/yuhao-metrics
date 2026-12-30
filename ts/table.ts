/**
 * 碼表文本 —— 從使用者的碼表文件到四張派生碼表。
 */

import { getWasmModule } from './wasm.js'

export type TableSeparator = '空格' | '製表符' | '逗號' | '分號'
export type TableFirstColumn = '字符' | '編碼'

/** 碼表的一行：字符、編碼、第幾選（該編碼下第幾個出現的不同字符，從 1 起）。 */
export type RawTableRow = [character: string, code: string, position: number]

/** 四張派生碼表，每個字恰好一個編碼。 */
export interface DerivedTables {
  /** 每個字最長的編碼。 */
  full: Map<string, string>
  /** 每個字最短的編碼。 */
  short: Map<string, string>
  /** 全碼補上 `_`（空格）或選重數字，即實際的擊鍵。 */
  fullWithSelection: Map<string, string>
  /** 簡碼補上 `_`（空格）或選重數字。 */
  shortWithSelection: Map<string, string>
}

/**
 * 解析碼表文本，只留單個漢字（基本區到擴展 J 區）的行，保持文件次序。
 *
 * 一行都沒留下時返回空數組，多半是分隔符或第一列類型設錯了。
 */
export async function parseCodeTable(
  text: string,
  separator: TableSeparator,
  firstColumn: TableFirstColumn
): Promise<RawTableRow[]> {
  const wasm = await getWasmModule()
  return wasm.parse_code_table(text, separator, firstColumn) as RawTableRow[]
}

/**
 * 由原始碼表生成四張派生表。
 *
 * `maxCodeLength` 為 0 時當 4；`terminators` 是編碼終止指示符，空表示方案沒有。
 */
export async function deriveTables(
  rows: RawTableRow[],
  maxCodeLength: number,
  terminators: string[] = []
): Promise<DerivedTables> {
  const wasm = await getWasmModule()
  const raw: any = wasm.derive_tables(
    JSON.stringify(rows),
    maxCodeLength,
    JSON.stringify(terminators)
  )
  return {
    full: new Map(raw.full),
    short: new Map(raw.short),
    fullWithSelection: new Map(raw.full_with_selection),
    shortWithSelection: new Map(raw.short_with_selection),
  }
}
