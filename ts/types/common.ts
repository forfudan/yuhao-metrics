/**
 * 來自不同語料庫的字頻。
 */

import type { CharFrequency } from './code-table.js'

export interface CharFrequencies {
  /** 知乎簡體 */
  zhihu: CharFrequency
  /** 北語簡體 */
  sc: CharFrequency
  /** 台標繁體 */
  tc: CharFrequency
  /** 古籍繁體 */
  guji: CharFrequency
}
