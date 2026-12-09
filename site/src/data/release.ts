// 配っている版。版・ファイルの名前・大きさ・URL は、ここだけに書く（ページの上の帯・入手の表・下の帯・検索エンジン向けの説明が、ここから引く）。
// 値は、GitHub の公開リリースから取った（2026-12-09、v2.11.0）。版を上げたら、次の結果で書き替える:
//   gh release view --repo s-orita-dev/jade-md --json tagName,assets
export const REPO = "https://github.com/s-orita-dev/jade-md"
export const VERSION = "2.11.0"

const download = (name: string) => `${REPO}/releases/download/v${VERSION}/${name}`

export interface ReleaseFile {
  name: string
  url: string
  /** 大きさ（バイト。GitHub の assets[].size） */
  bytes: number
}

export const SETUP: ReleaseFile = {
  name: `Jade-Setup-${VERSION}.exe`,
  url: download(`Jade-Setup-${VERSION}.exe`),
  bytes: 10104965,
}

export const ZIP: ReleaseFile = {
  name: `Jade-${VERSION}-win.zip`,
  url: download(`Jade-${VERSION}-win.zip`),
  bytes: 13216408,
}

/** 大きさの書き方。1 MB = 1024 × 1024 バイトで、小数 1 桁（エクスプローラーと同じ数になる） */
export const megabytes = (f: ReleaseFile) => `${(f.bytes / 1024 / 1024).toFixed(1)} MB`
