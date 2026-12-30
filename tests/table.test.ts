import { describe, it, expect } from 'vitest'
import { deriveTables, parseCodeTable } from '../ts'

describe('碼表文本', () => {
  it('跳過註釋、詞語與非漢字，並數出第幾選', async () => {
    const rows = await parseCodeTable('# 註\n的\tde\n地\tde\n詞語\tcy\na\tx\n', '製表符', '字符')
    expect(rows).toEqual([
      ['的', 'de', 1],
      ['地', 'de', 2],
    ])
  })

  it('一行都沒留下時是空數組', async () => {
    expect(await parseCodeTable('的,de', '製表符', '字符')).toEqual([])
  })

  it('派生表取最長與最短，並補上屏鍵', async () => {
    const rows = await parseCodeTable('d 的\ndwke 的\ndwke 地', '空格', '編碼')
    const t = await deriveTables(rows, 4)
    expect([...t.full]).toEqual([
      ['的', 'dwke'],
      ['地', 'dwke'],
    ])
    expect([...t.shortWithSelection]).toEqual([
      ['的', 'd_'],
      ['地', 'dwke2'],
    ])
    expect(t.fullWithSelection.get('地')).toBe('dwke2')
  })
})
