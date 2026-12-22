// ページに載せる、Rust 版 Jade の画面の絵。撮り方（窓の大きさ・テーマ・開くメモ・手順）は site/shots-src/ の ui-<名前>.json と take.mjs、
// 撮る道具は site/shots-src/take.mjs。絵は site/public/shots/<名前>.png。
// w・h は窓の大きさ（CSS の px）。画像は、撮った PC の拡大率 1.25 の分だけ大きい（窓 1128 × 888 → 画像 1410 × 1110）。
// 切り抜く所・印の場所は、どれも窓の CSS の px で書く（拡大率に左右されない）
export const SCALE = 1.25

export interface Shot {
  /** Dark の絵（<名前>.png）と Light の絵（<名前>-light.png）。見る人の明暗（prefers-color-scheme）で選ぶ。既定は Light */
  src: string
  light: string
  /** 窓の幅・高さ（CSS の px） */
  w: number
  h: number
}

const shot = (name: string, w: number, h: number): Shot => ({ src: `/shots/${name}.png`, light: `/shots/${name}-light.png`, w, h })

/** 体験版の窓（一覧の幅は既定）。動く画面も、この大きさで組んで縮める（絵と動く画面で、部品の場所がずれない） */
export const FIG_W = 1128
export const FIG_H = 888

export const SHOTS = {
  /** 検索エンジン・SNS 向けの絵（og:image）。窓 940×564 で撮った、初めの画面 */
  og: shot("hero", 940, 564),
  /** 体験版: 初めの画面（メモ「DB のバックアップ手順」を開いた所） */
  fig: shot("fig", FIG_W, FIG_H),
  /** 体験版で、「試す」を押した後の絵（動く画面を出さない画面で、体験版の絵をこれに替える）。押す所は shots-src/take.mjs の SHOTS */
  figDiagram: shot("fig-diagram", FIG_W, FIG_H),
  figTag: shot("fig-tag", FIG_W, FIG_H),
  figVars: shot("fig-vars", FIG_W, FIG_H),
  /** 変数を入れてコピーする窓に、前に入れた値（user・db）が入っている所（shots-src/ui-vars-filled.json の varValues） */
  varsFilled: shot("vars-filled", FIG_W, FIG_H),
  /** 幅の狭い画面の体験版（一覧を 340px に広げた窓。本文の欄だけを切り抜く。窓は幅 760px より狭くできないため） */
  phoneFig: shot("phone-fig", 784, 960),
} satisfies Record<string, Shot>

/** 「コマンドプロンプトと Jade」の節の右の窓（src/components/CmdPair.tsx）。左のペインと情報パネルを閉じた、Rust 版の窓の最小の大きさ 760×480。
 *  cmd-0 は作業メモ.md の 1 行目だけ、cmd-<n> は n 行足した所（shots-src/take.mjs が、Jade にファイルを読み直させて撮る） */
export const CMD_SHOTS: Shot[] = [0, 1, 2, 3].map((n) => shot(`cmd-${n}`, 760, 480))

/** 英語のページ（/en/）の絵。英語の画面と英語のサンプルの Vault で撮った物（shots-src/take.mjs --en）。窓の大きさと部品の場所は、日本語の絵と同じ */
const toEn = (s: Shot): Shot => ({ ...s, src: s.src.replace("/shots/", "/shots/en/"), light: s.light.replace("/shots/", "/shots/en/") })
export const SHOTS_EN = {
  og: toEn(SHOTS.og),
  fig: toEn(SHOTS.fig),
  figDiagram: toEn(SHOTS.figDiagram),
  varsFilled: toEn(SHOTS.varsFilled),
  phoneFig: toEn(SHOTS.phoneFig),
} satisfies Record<string, Shot>
export const CMD_SHOTS_EN: Shot[] = CMD_SHOTS.map(toEn)

/** Dark の絵を選ぶ条件（<source media>） */
export const DARK = "(prefers-color-scheme: dark)"

/** 画像の実際の大きさ（img の width・height に書く。絵を読む前から、箱の縦横比が決まる） */
export const px = (s: Shot) => ({ width: Math.round(s.w * SCALE), height: Math.round(s.h * SCALE) })

/** 切り抜く所（窓の CSS の px） */
export interface Rect {
  x: number
  y: number
  w: number
  h: number
}

/** 画像の px（測る道具が出す値）を、窓の CSS の px にする */
export const css = (imagePx: number) => imagePx / SCALE
