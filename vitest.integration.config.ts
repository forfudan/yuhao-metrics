import { defineConfig } from 'vitest/config'

/**
 * 集成測試的配置。
 *
 * 不從 `vite.config.ts` 合併：它排除了 `tests/integration-*.test.ts`，而 `mergeConfig` 對
 * 數組是追加，排除規則去不掉。
 */
export default defineConfig({
  test: {
    include: ['tests/integration-*.test.ts'],
    // 要從線上取數據，默認的 5 s 超時不夠。
    testTimeout: 120_000,
    hookTimeout: 120_000,
  },
})
