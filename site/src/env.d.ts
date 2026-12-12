/// <reference types="astro/client" />

interface ImportMetaEnv {
  /** 動く画面の置き場所（/demo/<中身の印>/）。astro.config.mjs の DEMO_BASE が、ビルドの時に埋める */
  readonly PUBLIC_DEMO_BASE: string
}
