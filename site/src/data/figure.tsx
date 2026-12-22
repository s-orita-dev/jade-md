// 体験版の下の「試す」の 3 つの操作（字・動く画面の操作・操作の後の絵）と、自動の再生の台本。2026-12-22 に、7 つから 3 つに減らした
// （下の節で見せる物と、タグの絞り込みだけを残した）
import { SHOTS, type Rect, type Shot } from "@/data/shots"

/** 動く画面の操作の名前（site/demo/control.js の window.jadeDemo.ops のうち、ページが使う物） */
export type Op = "diagram" | "tag" | "vars"

export interface Part {
  op: Op
  /** 押すと何が起きるか（読み上げの名前も、この字のまま。WCAG 2.5.3） */
  try: string
  /** 操作の後の絵と、その説明（動く画面を出さない画面で、体験版の絵をこれに替える） */
  shot: Shot
  shotAlt: string
}

/** 幅の狭い画面の体験版の絵: phone-fig.png の本文の紙（画像 428〜967 × 54〜965。紙の縁（画像 x 425・y 51）の内側から、
 *  表（画像 y 1030 から）の手前で切る） */
export const PHONE_RECT: Rect = { x: 342, y: 43, w: 432, h: 730 }

export const PARTS: Part[] = [
  {
    op: "diagram",
    try: "図のあるメモを開く",
    shot: SHOTS.figDiagram,
    shotAlt: "Jade の画面。一覧で「デプロイの流れ」を押して開いた。流れ図と数式のあるメモ",
  },
  {
    op: "tag",
    try: "タグで絞り込む",
    shot: SHOTS.figTag,
    shotAlt: "Jade の画面。「タグ」を開いて「infra」を押したので、一覧が tag:infra で絞り込まれている",
  },
  {
    op: "vars",
    try: "変数を入れてコピー",
    shot: SHOTS.figVars,
    shotAlt: "Jade の画面。変数を入れてコピーする窓が開いている",
  },
]

/** 自動の再生の場面: null は初めの画面、"type" は本文に字を打つ場面（site/demo/control.js の jadeDemo.play）、ほかは「試す」の操作 */
export type Scene = Op | "type" | null

/** 自動の再生の台本（2026-12-12、ユーザーの指示「Inkdrop のような動きのあるページ」）。場面と、場面ができてから見せる長さ（ms）。
 *  初めの画面 → 字を打つ（書いたそばから見た目になる所）→「試す」の 3 つを、並びの順に。最後まで行ったら、初めの画面に戻って繰り返す。
 *  場面と場面の間は、動く画面を読み直して初めの画面に戻す（1〜2 秒。その間は初めの絵が出る） */
export const SCRIPT: { scene: Scene; hold: number }[] = [
  { scene: null, hold: 2000 },
  { scene: "type", hold: 2500 },
  { scene: "diagram", hold: 3200 },
  { scene: "tag", hold: 2600 },
  { scene: "vars", hold: 3000 },
]

/** 体験版の初めの絵の説明 */
export const FIG_ALT =
  "Jade の画面。左にステータス・タグ・フォルダの一覧、右に、リンクとタグ・コールアウト・チェックリスト・コードブロック・表のあるメモ「DB のバックアップ手順」"
