// 畳む節「画面の見方」の中身: 7 つの部品の名前・キー・説明・小さい絵と、サイドバーの絵。
// 「試す」の行は押しても説明を出さないので、部品の説明はここで読む（幅の狭い画面では、「試す」の行も出さない）。
// 幅 801px 以上は、字だけを 2 列に並べ、小さい絵とサイドバーの絵は出さない（page.css の .guide）。
// ブラウザーでは動かさない（HTML に書き出すだけ）。文は src/data/figure.tsx の PARTS を引く
import { Fragment, type CSSProperties } from "react"
import { cn } from "cn"
import { Kbd } from "@/components/ui/kbd"
import { PARTS, SIDE_RECT, type Part } from "@/data/figure"
import { SHOTS, px, type Rect, type Shot } from "@/data/shots"

/** 切り抜きの数字（--iw・--x・--y・--w・--h。page.css の .crop） */
const cropVars = (shot: Shot, r: Rect): CSSProperties =>
  ({ "--iw": shot.w, "--x": r.x, "--y": r.y, "--w": r.w, "--h": r.h }) as CSSProperties

function Item({ p }: { p: Part }) {
  return (
    <div className="gp">
      <h3>
        {p.name}
        {p.key ? <Kbd>{p.key}</Kbd> : null}
      </h3>
      <p>{p.body}</p>
      {p.mshot ? (
        <span className={cn("m-shot crop", p.mshot.slim && "slim")} style={cropVars(p.mshot.shot, p.mshot.rect)}>
          <img src={p.mshot.shot.src} {...px(p.mshot.shot)} loading="lazy" decoding="async" alt={p.mshot.alt} />
        </span>
      ) : null}
    </div>
  )
}

export default function PartsGuide() {
  const firstSide = PARTS.findIndex((p) => p.area === "side")
  return (
    <div className="guide">
      {PARTS.map((p, i) => (
        <Fragment key={p.op}>
          {/* サイドバーの部品の前に、サイドバーの絵を挟む */}
          {i === firstSide ? (
            <figure className="side-fig" style={{ "--sw": SIDE_RECT.w } as CSSProperties}>
              <span className="screen crop" style={cropVars(SHOTS.phoneSide, SIDE_RECT)}>
                <img
                  src={SHOTS.phoneSide.src}
                  {...px(SHOTS.phoneSide)}
                  loading="lazy"
                  decoding="async"
                  alt="Jade のサイドバー。上から、設定の歯車、検索の欄、新規メモ、ステータス、タグ、フォルダとメモの一覧"
                />
              </span>
              <figcaption className="cap">左のサイドバーです。上から、設定の歯車・検索・ステータスとタグ・一覧が並びます。</figcaption>
            </figure>
          ) : null}
          <Item p={p} />
        </Fragment>
      ))}
    </div>
  )
}
