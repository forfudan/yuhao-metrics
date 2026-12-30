import { defineConfig } from 'vite'
import { configDefaults } from 'vitest/config'
import dts from 'vite-plugin-dts'
import { resolve } from 'path'

export default defineConfig({
  test: {
    // 集成測試要聯網，數據也會變，用 `pnpm test:integration` 單獨跑。
    exclude: [...configDefaults.exclude, 'tests/integration-*.test.ts'],
  },
  plugins: [
    dts({
      // 本庫是多入口，而 rollup 只能攤平一個入口，所以逐檔輸出聲明。
      rollupTypes: false,
      tsconfigPath: './tsconfig.json'
    })
  ],
  build: {
    lib: {
      entry: {
        index: resolve(__dirname, 'ts/index.ts'),
        'stats/index': resolve(__dirname, 'ts/stats/index.ts'),
        'charset/index': resolve(__dirname, 'ts/charset/index.ts'),
        'data/index': resolve(__dirname, 'ts/data/index.ts'),
        'types/index': resolve(__dirname, 'ts/types/index.ts')
      }
    },
    rollupOptions: {
      // 兩個 wasm-pack 產物目錄都不進 bundle：它們由 wasm-pack 生成並隨包發佈。
      external: [/^\.\.\/wasm(-node)?\//],
      // 本包是 `"type": "module"`，CJS 產物的擴展名必須是 `.cjs`，所以兩種格式各一份 output。
      output: [
        {
          format: 'es',
          preserveModules: false,
          exports: 'named',
          entryFileNames: ({ name }) =>
            name.includes('/') ? `${name.replace('/index', '')}/index.js` : `${name}.js`,
          // 共用塊單獨放，免得跟入口撞名撞出 index2.js 這種東西
          chunkFileNames: 'chunks/[name]-[hash].js'
        },
        {
          format: 'cjs',
          preserveModules: false,
          exports: 'named',
          entryFileNames: ({ name }) =>
            name.includes('/') ? `${name.replace('/index', '')}/index.cjs` : `${name}.cjs`,
          chunkFileNames: 'chunks/[name]-[hash].cjs'
        }
      ]
    }
  }
})
