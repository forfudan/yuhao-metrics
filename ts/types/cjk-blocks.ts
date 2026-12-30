/**
 * 一個 CJK 統一漢字區塊。
 */
export interface CJKBlock {
  /** 區塊 id，如 `cjk_basic`、`cjk_a`。 */
  id: string
  /** 區塊名稱，如「CJK基本區」。 */
  name: string
  /** Unicode 起始碼位（閉區間）。 */
  start: number
  /**
   * Unicode 結束碼位（閉區間）。
   *
   * 是該區塊實際填充到的碼位，不是名義上界。字集歸屬與理論字數都按它算。
   */
  end: number
  /**
   * Unicode 分給該區塊的名義上界（閉區間）。與 `end` 相等表示已填滿。
   */
  nominalEnd: number
}
