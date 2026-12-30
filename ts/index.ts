// 公開 API。計算都在 Rust 裏，這裏只是包裝。
export * from './types/index.js'
export * from './stats/index.js'
export * from './charset/index.js'
export * from './table.js'
export * from './data/index.js'
export * from './utils/index.js'

export { getWasmModule, isWasmLoaded, serializeCodeTable } from './wasm.js'
export type { WasmModule, CodeTableJson } from './wasm.js'
