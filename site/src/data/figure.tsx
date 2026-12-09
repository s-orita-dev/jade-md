// 図 1（「画面の見方」）の 7 つの部品。一覧の番号・名前・キー・説明・試すボタン・動く画面の操作・操作の後の絵・図の印の場所を、
// この 1 つの表に持つ（一覧と図と動く画面が、同じ行を引く）。文言は下絵 C（site/design/c.html 374〜449 行）を、Rust 版に合わせて直した物。
// 印の場所は、Rust 版の絵（site/public/shots/fig.png ほか）の画素から測った値（画像の px を css() で窓の CSS の px にする）。
// 番号は、図のまわりを 1 から順に回る（DESIGN.md 4.3）。Rust 版は歯車がサイドバーの上にあるので、C 案の 4〜6 の順（一覧・ステータスとタグ・設定）を、
// 設定・一覧・ステータスとタグに並べ替えた（右の本文 → 上の帯を右から左 → 左のサイドバーを上から下 → 右のコピーのボタン）
import type { ReactNode } from "react"
import { Kbd } from "@/components/ui/kbd"
import { SHOTS, css, type Rect, type Shot } from "@/data/shots"

/** 動く画面の操作の名前（site/demo/control.js の window.jadeDemo.ops と同じ） */
export type Op = "cursor" | "panel" | "find" | "diagram" | "tag" | "settings" | "vars"

/** 印。side は、番号の丸を置く余白（r: 右、l: 左、t: 上）。x・y は、線の先の点（窓の CSS の px） */
export interface Mark {
  side: "r" | "l" | "t"
  x: number
  y: number
  /** 左から引いて、2 つの部品に分かれる線。bx は分かれる所の x、y1・y2 は 2 つの点の y（窓の CSS の px） */
  fork?: { bx: number; y1: number; y2: number }
}

/** 幅の狭い画面の印。線は引かず、番号の丸だけを、指す物のすぐ横に置く（DESIGN.md 2.3 の 21）。
 *  x・y は、指す物の端とその高さの真ん中（窓の CSS の px）。left は、丸を点の左に置く */
export interface PhoneMark {
  x: number
  y: number
  left?: boolean
}

export interface Part {
  n: number
  op: Op
  name: string
  key?: string
  body: ReactNode
  /** 試すボタンの文言 */
  tryLabel: string
  /** 操作の後の絵と、その説明 */
  shot: Shot
  shotAlt: string
  /** 幅の狭い画面で、どの一覧に入るか（a: 図 1 の下、b: 図 1 の続き（サイドバー）の下、c: 最後） */
  group: "a" | "b" | "c"
  mark: Mark
  /** 幅の狭い画面の、本文の切り抜き（図 1）に置く印。無い部品は、狭い画面の図 1 に印を出さない */
  phone?: PhoneMark
  /** 幅の狭い画面の、サイドバーの切り抜き（図 1 の続き）に置く印 */
  side?: Mark
  /** 幅の狭い画面で、説明に添える小さい絵（slim は幅の狭い絵） */
  mshot?: { shot: Shot; rect: Rect; alt: string; slim?: boolean }
}

/** 幅の狭い画面の図 1: phone-fig.png の本文の欄（画像 440〜962.5 × 47.5〜975。枠の線（画像 x 435・y 45）と右のスクロールの印（x 968〜971）の内側。
 *  表（画像 y 1011 から）の手前で切る） */
export const PHONE_RECT: Rect = { x: 352, y: 38, w: 418, h: 742 }

/** 幅の狭い画面の、図 1 の続き: phone-side.png（幅 784px・高さ 744px の窓）のサイドバー（幅 340px）の全部。歯車の段から、タグの欄まで */
export const SIDE_RECT: Rect = { x: 0, y: 0, w: 340, h: 744 }

export const PARTS: Part[] = [
  {
    n: 1,
    op: "cursor",
    name: "本文",
    body: (
      <>
        書いたそばから、Markdown の<span className="ph">見た目</span>になります。カーソルを入れた所だけ、記号が出ます。
      </>
    ),
    tryLabel: "見出しにカーソルを入れる",
    shot: SHOTS.figCursor,
    shotAlt: "Jade の画面。見出しの行にカーソルを入れたので、その行だけ「## 手順」と記号ごと出ている",
    group: "a",
    // 見出し「手順」（画像 412〜466 × 502〜527）の右の端から 6px
    mark: { side: "r", x: css(472), y: css(514.5) },
    phone: { x: css(527), y: css(586.5) },
  },
  {
    n: 2,
    op: "panel",
    name: "リンクと情報パネル",
    key: "Ctrl+Shift+O",
    body: (
      <>
        メモは <code>[[メモへのリンク]]</code> でつなぎます。情報パネルに、開いているメモのアウトライン・バックリンク・タグが並びます。
      </>
    ),
    tryLabel: "情報パネルを開く",
    shot: SHOTS.figPanel,
    shotAlt: "Jade の画面。右に情報パネルが開き、アウトライン・バックリンク・タグが並んでいる",
    group: "a",
    // 題名の帯の情報パネルのボタン tb-info（画像 1208〜1224 × 17〜29。apps/jade-gpui/src/app/titlebar.rs 173 行）の上
    mark: { side: "t", x: css(1216), y: css(12) },
    // 情報パネルの、アウトラインから、タグの欄の下の線（画像 y 690）まで（fig-panel.png の画像 1097.5〜1410 × 66〜696）。
    // 2026-12-08 まで「このメモ」のタグ（画像 y 510）で切っていて、タグの欄の枠に下の線が無かった（初見の審査役の指摘）
    mshot: { shot: SHOTS.figPanel, rect: { x: 878, y: 53, w: 250, h: 504 }, alt: "情報パネル。アウトライン、バックリンク、タグ", slim: true },
  },
  {
    n: 3,
    op: "find",
    name: "探す窓",
    key: "Ctrl+P",
    body: (
      <>
        <Kbd>Ctrl+P</Kbd> を押して、名前の一部を打ちます。場所の行を押しても開きます。<span className="ph"><Kbd>Ctrl+Shift+P</Kbd> は</span>コマンドパレットです。
      </>
    ),
    tryLabel: "「手順」で探す",
    shot: SHOTS.figFind,
    shotAlt: "Jade の画面。本文の上に、メモを名前で探す窓が開いている。「手順」と打つと、名前に「手順」を含むメモが 2 件出る",
    group: "a",
    // 本文の上の場所の行（画像 380〜725 × 55〜69。押すと探す窓が開く。titlebar.rs 230〜255 行）の、字の右（行の高さの真ん中）。
    // 点の輪（9px）が字から離れるように、字の右端から 17px（図が最も小さい幅 801px の倍率 0.575 で 3.3px、1440px で 5.8px 離れる。測った）。
    // 2026-12-08 まで字の上（y 52）に置いていて、点がタブの列との境の線に載り、どちらを指すか分からなかった（初見の審査役の指摘）
    mark: { side: "t", x: css(742), y: css(62) },
    // 狭い画面の本文の切り抜きでは、場所の行（画像 455〜800 × 55〜69）の右
    phone: { x: css(806), y: css(62) },
    // 探す窓（phone-find.png。入力の欄の上の線 y 61 から、結果の枠の下の線 y 244 まで。画像 440〜965 × 48〜256）
    mshot: {
      shot: SHOTS.phoneFind,
      rect: { x: 352, y: 38.4, w: 420, h: 166.4 },
      alt: "メモを名前で探す窓。「手順」と打つと、名前に「手順」を含むメモが 2 件出る",
    },
  },
  {
    n: 4,
    op: "settings",
    name: "設定",
    body: <>左上の歯車から、テーマと形（窓枠・ブロック）を選べます。</>,
    tryLabel: "設定を開く",
    shot: SHOTS.figSettings,
    shotAlt: "Jade の画面。設定の窓が開いている",
    group: "b",
    // サイドバーの上の歯車 rail-settings（画像 313〜333 × 13〜33。apps/jade-gpui/src/app/sidebar.rs 438 行）の上
    mark: { side: "t", x: css(323), y: css(9) },
    // phone-side.png の歯車（画像 388〜408 × 13〜33）の上
    side: { side: "t", x: css(398), y: css(9) },
  },
  {
    n: 5,
    op: "diagram",
    name: "一覧",
    key: "Ctrl+Shift+B",
    body: (
      <>
        開いたフォルダの <code>.md</code> が、そのまま並びます。メモを押すと、開きます。
      </>
    ),
    tryLabel: "図のあるメモを開く",
    shot: SHOTS.figDiagram,
    shotAlt: "Jade の画面。一覧で「デプロイの流れ」を押して開いた。流れ図と数式のあるメモ",
    group: "b",
    // 一覧の 1 行目「Vault」（画像 38〜303 × 135〜150）の左
    mark: { side: "l", x: css(24), y: css(142.5) },
    // phone-side.png でも同じ所（画像 38〜378 × 135〜150）
    side: { side: "l", x: css(24), y: css(142.5) },
  },
  {
    n: 6,
    op: "tag",
    name: "ステータスとタグ",
    body: <>タグやステータスの行を押すと、一覧を絞り込めます。</>,
    tryLabel: "タグ「infra」で絞り込む",
    shot: SHOTS.figTag,
    shotAlt: "Jade の画面。タグの欄の「infra」を押したので、一覧が tag:infra で絞り込まれている",
    group: "b",
    // ステータスの欄の 1 行目「進行中」（画像 y 722）と、タグの欄の 1 行目「dev」（画像 y 880）。分かれる所は、欄の枠の線（画像 x 10）の外
    mark: { side: "l", x: css(20), y: css(801), fork: { bx: css(5), y1: css(722), y2: css(880) } },
    // phone-side.png の「進行中」（画像 y 594〜611）と「dev」（画像 y 753〜767）
    side: { side: "l", x: css(20), y: css(681.25), fork: { bx: css(5), y1: css(602.5), y2: css(760) } },
  },
  {
    n: 7,
    op: "vars",
    name: "変数付きコピー",
    body: (
      <>
        コードブロックのコピーのボタンです。押すと、値を聞かれます。流れは、<a href="#vars">下の「変数付きコピー」</a>にあります。
      </>
    ),
    tryLabel: "コピーのボタンを押す",
    shot: SHOTS.figVars,
    shotAlt: "Jade の画面。変数を入れてコピーする窓が開いている",
    group: "c",
    // コードブロックのコピーのボタン（画像 1304〜1346 × 712〜736。6 倍に拡大して測った）の右の端から 3px
    mark: { side: "r", x: css(1349), y: css(724) },
    // 狭い画面では、ボタン（phone-fig.png の画像 894〜936 × 784〜809）の左に置く
    phone: { x: css(890), y: css(796.5), left: true },
  },
]

/** 図 1 の初めの絵の説明 */
export const FIG_ALT =
  "Jade の画面（テーマ「Solarized Osaka」）。左に一覧・ステータス・タグ、右に、リンクとタグ・コールアウト・チェックリスト・コードブロック・表のあるメモ「DB のバックアップ手順」"
