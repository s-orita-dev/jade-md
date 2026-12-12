// 体験版の上の「試す」の 7 つの部品。ボタンの字・名前・キー・説明・動く画面の操作・操作の後の絵・「画面の見方」に添える小さい絵を、
// この 1 つの表に持つ（「試す」の行と、畳む節の「画面の見方」と、動く画面が、同じ行を引く）。文言は下絵 C（site/design/c.html 374〜449 行）を、
// Rust 版に合わせて直した物。並びは、画面のまわりを回る順（右の本文 → 上の帯を右から左 → 左のサイドバーを上から下 → 右のコピーのボタン）。
// 2026-12-11 に、図の番号の印と「画面の見方」の一覧を外したので、印の場所と番号は持たない（DESIGN.md 冒頭の「組み替え」）
import type { ReactNode } from "react"
import { Kbd } from "@/components/ui/kbd"
import { SHOTS, type Rect, type Shot } from "@/data/shots"

/** 動く画面の操作の名前（site/demo/control.js の window.jadeDemo.ops と同じ） */
export type Op = "cursor" | "panel" | "find" | "diagram" | "tag" | "settings" | "vars"

export interface Part {
  op: Op
  /** 「試す」のボタンの字。押すと何が起きるかが分かる短い言い方（読み上げの名前も、この字のまま。WCAG 2.5.3） */
  try: string
  /** 「試す」のボタンの title（する操作を、略さずに書いた物） */
  tryLabel: string
  /** 部品の名前（「画面の見方」の見出し） */
  name: string
  key?: string
  body: ReactNode
  /** 操作の後の絵と、その説明（動く画面を出さない画面で、体験版の絵をこれに替える） */
  shot: Shot
  shotAlt: string
  /** 部品のある所（main: 本文と上の帯、side: 左のサイドバー）。幅の狭い画面の「画面の見方」で、サイドバーの絵をどこに挟むかを決める */
  area: "main" | "side"
  /** 幅の狭い画面の「画面の見方」で、説明に添える小さい絵（slim は幅の狭い絵） */
  mshot?: { shot: Shot; rect: Rect; alt: string; slim?: boolean }
}

/** 幅の狭い画面の体験版の絵: phone-fig.png の本文の欄（画像 440〜962.5 × 47.5〜975。枠の線（画像 x 435・y 45）と右のスクロールの印（x 968〜971）の内側。
 *  表（画像 y 1011 から）の手前で切る） */
export const PHONE_RECT: Rect = { x: 352, y: 38, w: 418, h: 742 }

/** 幅の狭い画面の「画面の見方」のサイドバーの絵: phone-side.png（幅 784px・高さ 744px の窓）のサイドバー（幅 340px）の全部。歯車の段から、タグの欄まで */
export const SIDE_RECT: Rect = { x: 0, y: 0, w: 340, h: 744 }

export const PARTS: Part[] = [
  {
    op: "cursor",
    try: "見出しにカーソル",
    tryLabel: "見出しにカーソルを入れる",
    name: "本文",
    body: (
      <>
        書いたそばから、Markdown の<span className="ph">見た目</span>になります。カーソルを入れた所だけ、記号が出ます。
      </>
    ),
    shot: SHOTS.figCursor,
    shotAlt: "Jade の画面。見出しの行にカーソルを入れたので、その行だけ「## 手順」と記号ごと出ている",
    area: "main",
  },
  {
    op: "panel",
    try: "情報パネル",
    tryLabel: "情報パネルを開く",
    name: "リンクと情報パネル",
    key: "Ctrl+Shift+O",
    body: (
      <>
        メモは <code>[[メモへのリンク]]</code> でつなぎます。情報パネルに、開いているメモのアウトライン・バックリンク・タグが並びます。
      </>
    ),
    shot: SHOTS.figPanel,
    shotAlt: "Jade の画面。右に情報パネルが開き、アウトライン・バックリンク・タグが並んでいる",
    area: "main",
    // 情報パネルの、アウトラインから、タグの欄の下の線（画像 y 690）まで（fig-panel.png の画像 1097.5〜1410 × 66〜696）。
    // 2026-12-08 まで「このメモ」のタグ（画像 y 510）で切っていて、タグの欄の枠に下の線が無かった（初見の審査役の指摘）
    mshot: { shot: SHOTS.figPanel, rect: { x: 878, y: 53, w: 250, h: 504 }, alt: "情報パネル。アウトライン、バックリンク、タグ", slim: true },
  },
  {
    op: "find",
    try: "「手順」で探す",
    tryLabel: "「手順」で探す",
    name: "探す窓",
    key: "Ctrl+P",
    body: (
      <>
        {/* キー（Ctrl+P）は、名前の横の札に出るので、文では繰り返さない（2026-12-11。「試す」の説明で、札が 2 つ並んだ） */}
        名前の一部を打ちます。場所の行を押しても開きます。<span className="ph"><Kbd>Ctrl+Shift+P</Kbd> は</span>コマンドパレットです。
      </>
    ),
    shot: SHOTS.figFind,
    shotAlt: "Jade の画面。本文の上に、メモを名前で探す窓が開いている。「手順」と打つと、名前に「手順」を含むメモが 2 件出る",
    area: "main",
    // 探す窓（phone-find.png。入力の欄の上の線 y 61 から、結果の枠の下の線 y 244 まで。画像 440〜965 × 48〜256）
    mshot: {
      shot: SHOTS.phoneFind,
      rect: { x: 352, y: 38.4, w: 420, h: 166.4 },
      alt: "メモを名前で探す窓。「手順」と打つと、名前に「手順」を含むメモが 2 件出る",
    },
  },
  {
    op: "settings",
    try: "設定",
    tryLabel: "設定を開く",
    name: "設定",
    body: <>左上の歯車から、テーマと形（窓枠・ブロック）を選べます。</>,
    shot: SHOTS.figSettings,
    shotAlt: "Jade の画面。設定の窓が開いている",
    area: "side",
  },
  {
    op: "diagram",
    try: "図のあるメモ",
    tryLabel: "図のあるメモを開く",
    name: "一覧",
    key: "Ctrl+Shift+B",
    body: (
      <>
        開いたフォルダの <code>.md</code> が、そのまま並びます。メモを押すと、開きます。
      </>
    ),
    shot: SHOTS.figDiagram,
    shotAlt: "Jade の画面。一覧で「デプロイの流れ」を押して開いた。流れ図と数式のあるメモ",
    area: "side",
  },
  {
    op: "tag",
    try: "タグで絞り込む",
    tryLabel: "タグ「infra」で絞り込む",
    name: "ステータスとタグ",
    body: <>タグやステータスの行を押すと、一覧を絞り込めます。</>,
    shot: SHOTS.figTag,
    shotAlt: "Jade の画面。タグの欄の「infra」を押したので、一覧が tag:infra で絞り込まれている",
    area: "side",
  },
  {
    op: "vars",
    try: "変数付きコピー",
    tryLabel: "コピーのボタンを押す",
    name: "変数付きコピー",
    body: (
      <>
        コードブロックのコピーのボタンです。押すと、値を聞かれます。流れは、<a href="#vars">下の「変数付きコピー」</a>にあります。
      </>
    ),
    shot: SHOTS.figVars,
    shotAlt: "Jade の画面。変数を入れてコピーする窓が開いている",
    area: "main",
  },
]

/** 自動の再生の場面: null は初めの画面、"type" は本文に字を打つ場面（site/demo/control.js の jadeDemo.play）、ほかは「試す」の操作 */
export type Scene = Op | "type" | null

/** 自動の再生の台本（2026-12-12、ユーザーの指示「Inkdrop のような動きのあるページ」）。場面と、場面ができてから見せる長さ（ms）。
 *  初めの画面 → 字を打つ（書いたそばから見た目になる所。売りが一番伝わる場面なので、先頭に置く）→「試す」の 7 つを、ボタンの並びの順に。
 *  最後まで行ったら、初めの画面に戻って繰り返す。場面と場面の間は、動く画面を読み直して初めの画面に戻す（1〜2 秒。その間は初めの絵が出る） */
export const SCRIPT: { scene: Scene; hold: number }[] = [
  { scene: null, hold: 2000 },
  { scene: "type", hold: 2500 },
  { scene: "cursor", hold: 2600 },
  { scene: "panel", hold: 2600 },
  { scene: "find", hold: 2600 },
  { scene: "settings", hold: 2400 },
  { scene: "diagram", hold: 3200 },
  { scene: "tag", hold: 2600 },
  { scene: "vars", hold: 3000 },
]

/** 体験版の初めの絵の説明 */
export const FIG_ALT =
  "Jade の画面（テーマ「Solarized Osaka」）。左に一覧・ステータス・タグ、右に、リンクとタグ・コールアウト・チェックリスト・コードブロック・表のあるメモ「DB のバックアップ手順」"
