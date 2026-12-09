// 最初の 1 画面の「画面の見方」: 左の一覧（①〜⑦）と、右の図 1（Rust 版の画面と、番号の印と線）。下絵 C（site/design/c.html の #fig）の仕組みを、
// shadcn/ui の部品（一覧は ToggleGroup、ボタンは Button、キーは Kbd）で組み直した物。文と印の表は src/data/figure.tsx。
//
// 動く画面: 幅の広い画面（マウスのある画面で、図の枠が 700px 以上）では、図 1 の上に動く画面（/demo/app/index.html。別の会話
// demo-rust-look が、Rust 版の見た目に合わせて作る）を、絵と同じ大きさ（1128×888）で組んで重ねる。中の操作は window.jadeDemo の
// run(操作の名前)・reset() だけで行い、中の部品の名前（セレクター）は、このページに書かない（site/demo/control.js）。
// 動く画面が無い・読めない・動かせないときと、幅の狭い画面では、絵のまま。一覧のボタンは、図 1 を、その操作の後の Rust 版の絵に替える。
// 動く画面をじかに触ったら、印を消す（画面が変わると、印の場所が合わなくなる）。「初めの画面に戻す」で、印と初めの画面に戻る
import { useCallback, useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react"
import { cn } from "cn"
import { Button } from "@/components/ui/button"
import { Kbd } from "@/components/ui/kbd"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import { FIG_ALT, PARTS, PHONE_RECT, SIDE_RECT, type Mark, type Part } from "@/data/figure"
import { FIG_H, FIG_W, SHOTS, px, type Rect, type Shot } from "@/data/shots"

/** 動く画面の窓口（site/demo/control.js の window.jadeDemo） */
interface JadeDemo {
  ready: Promise<void>
  ops: string[]
  run(op: string): Promise<void>
  reset(): void
}

/** 動く画面を重ねる、図の枠の幅の下限（これより狭いと、アプリの字が読めない） */
const LIVE_MIN = 700
/** 動く画面のテーマ（図 1 の絵と同じ） */
const LIVE_THEME = "solarized-osaka"
/** 動く画面の場所。テーマは住所の ?theme= で渡す（初めから Solarized Osaka で組むので、暗い既定のテーマが一瞬も出ない） */
const LIVE_SRC = `/demo/app/index.html?theme=${LIVE_THEME}`
/** 読み直しを待つ長さの上限（これを過ぎたら、絵のまま続ける） */
const RELOAD_LIMIT = 15000

const pc = (v: number, of: number) => `${((v / of) * 100).toFixed(3)}`

/** 印の場所を、絵の幅・高さに対する割合（CSS の変数）にする */
function markVars(m: Mark, w: number, h: number): Record<string, string> {
  const v: Record<string, string> = { "--x": pc(m.x, w), "--y": pc(m.y, h) }
  if (m.fork) Object.assign(v, { "--bx": pc(m.fork.bx, w), "--y1": pc(m.fork.y1, h), "--y2": pc(m.fork.y2, h) })
  return v
}

/** 幅の狭い画面の図 1 の切り抜き（page.css の 800px 以下の #fig-a・#screen）。--pw は、図の幅の上限（撮った大きさより大きくしない） */
const phoneVars = {
  "--piw": SHOTS.phoneFig.w,
  "--px": PHONE_RECT.x,
  "--py": PHONE_RECT.y,
  "--pw-n": PHONE_RECT.w,
  "--ph-n": PHONE_RECT.h,
  "--pw": `${PHONE_RECT.w}px`,
} as CSSProperties

/** 切り抜きの数字（--iw・--x・--y・--w・--h。page.css の .crop） */
const cropVars = (shot: Shot, r: Rect): CSSProperties =>
  ({ "--iw": shot.w, "--x": r.x, "--y": r.y, "--w": r.w, "--h": r.h }) as CSSProperties

function Marks({
  parts,
  pick,
  w,
  h,
  sel,
  hot,
  onPick,
  onHot,
  phone,
}: {
  parts: Part[]
  pick: (p: Part) => Mark | undefined
  w: number
  h: number
  sel: number
  hot: number
  onPick: (n: number) => void
  onHot: (n: number) => void
  phone?: Rect
}) {
  return (
    <ol className="marks" aria-hidden="true">
      {parts.map((p) => {
        const m = pick(p)
        if (!m) return null
        const vars: Record<string, string> = markVars(m, w, h)
        // 幅の狭い画面の印（本文の切り抜きに対する割合）。持たない印は、狭い画面では出さない
        if (phone && p.phone) {
          vars["--mx"] = pc(p.phone.x - phone.x, phone.w)
          vars["--my"] = pc(p.phone.y - phone.y, phone.h)
        }
        return (
          <li
            key={p.n}
            data-n={p.n}
            className={cn(m.side, m.fork && "lf", phone && p.phone?.left && "ml", phone && p.phone && "mp", sel === p.n && "on", hot === p.n && "hot")}
            style={vars as CSSProperties}
            onClick={() => onPick(p.n)}
            onMouseOver={() => onHot(p.n)}
            onMouseOut={() => onHot(0)}
          >
            <span className="ln" />
            {m.fork ? <span className="fk" /> : null}
            <b>{p.n}</b>
          </li>
        )
      })}
    </ol>
  )
}

export default function FigureGuide({ say }: { say?: ReactNode }) {
  const [sel, setSel] = useState(1)
  const [hot, setHot] = useState(0)
  const [acted, setActed] = useState(false)
  const [shot, setShot] = useState<{ shot: Shot; alt: string }>({ shot: SHOTS.fig, alt: FIG_ALT })
  /** 動く画面を読み込んだか（1 度読んだら外さない。狭めたときは隠すだけ） */
  const [frameOn, setFrameOn] = useState(false)
  /** 動く画面の jadeDemo.ready が済んだか */
  const [ready, setReady] = useState(false)
  /** 図の枠が、動く画面を出せる幅か */
  const [wide, setWide] = useState(false)
  const live = frameOn && ready && wide

  const boxRef = useRef<HTMLDivElement>(null)
  const frameRef = useRef<HTMLIFrameElement>(null)
  const apiRef = useRef<JadeDemo | null>(null)
  // 非同期の手（run・restore）は、描いた時点の値ではなく、今の値を見る
  const liveRef = useRef(false)
  liveRef.current = live
  const actedRef = useRef(false)
  actedRef.current = acted
  const reloadWaiters = useRef<(() => void)[]>([])

  // 枠の幅を見て、動く画面の縮め方（--s）と、出せる幅かを決める。?still（撮影）と、マウスの無い画面では読み込まない
  useEffect(() => {
    const box = boxRef.current
    if (!box) return
    const still = /[?&]still\b/.test(location.search)
    const fine = matchMedia("(pointer: fine)").matches
    const fit = () => {
      const w = box.clientWidth
      box.style.setProperty("--s", String(w / FIG_W))
      const ok = w >= LIVE_MIN
      setWide(ok)
      if (ok && fine && !still) setFrameOn(true)
    }
    const ro = new ResizeObserver(fit)
    ro.observe(box)
    fit()
    return () => ro.disconnect()
  }, [])

  const touched = useCallback(() => setActed(true), [])

  // 動く画面を読み終えたら（読み直しの後も）、窓口ができるのを待って、重ねる
  const onFrameLoad = useCallback(async () => {
    const win = frameRef.current?.contentWindow as (Window & { jadeDemo?: JadeDemo }) | null | undefined
    const api = win?.jadeDemo
    // 動かせないときは、読み直しを待っている restore をすぐ起こす（run は絵に替える）
    const giveUp = () => {
      reloadWaiters.current.splice(0).forEach((f) => f())
    }
    if (!win || !api) {
      console.warn("動く画面に window.jadeDemo が無いので、絵のままにします")
      giveUp()
      return
    }
    try {
      await api.ready
    } catch (e) {
      console.warn("動く画面の準備ができないので、絵のままにします:", e)
      giveUp()
      return
    }
    apiRef.current = api
    // じかに触ったら、印を消す（キーで操作したときも、マウスで押したときも）
    win.document.addEventListener("pointerdown", touched, true)
    win.document.addEventListener("keydown", touched, true)
    setReady(true)
  }, [touched])

  // 読み直しを待っている restore は、ready が描き終わってから起こす。setReady の直後に起こすと、続く run が描き直す前の
  // liveRef（false）を見て、動く画面を動かさずに、下の絵だけを替えていた（2026-12-08、design/tools/c-acts.mjs site の 2〜7 で落ちた）
  useEffect(() => {
    if (ready) reloadWaiters.current.splice(0).forEach((f) => f())
  }, [ready])

  // 初めの画面に戻す。動く画面は読み直す（読み直している間は、同じ見た目の初めの絵が出ている）
  const restore = useCallback(async () => {
    setActed(false)
    setShot({ shot: SHOTS.fig, alt: FIG_ALT })
    const api = apiRef.current
    if (!liveRef.current || !api) return
    setReady(false)
    await new Promise<void>((resolve) => {
      const timer = setTimeout(resolve, RELOAD_LIMIT)
      reloadWaiters.current.push(() => {
        clearTimeout(timer)
        resolve()
      })
      api.reset()
    })
  }, [])

  // 一覧の「試す」ボタン: 動く画面があれば、その操作をさせる。無ければ・できなければ、操作の後の絵に替える
  const run = useCallback(
    async (p: Part) => {
      setSel(p.n)
      if (actedRef.current) await restore()
      setActed(true)
      const api = apiRef.current
      if (liveRef.current && api) {
        try {
          await api.run(p.op)
          return
        } catch (e) {
          console.warn(`動く画面で「${p.op}」ができないので、絵に替えます:`, e)
          setReady(false)
        }
      }
      setShot({ shot: p.shot, alt: p.shotAlt })
    },
    [restore]
  )

  const legend = (group: Part["group"]) => {
    const items = PARTS.filter((p) => p.group === group)
    return (
      <ol className="legend" id={`legend-${group}`} start={items[0].n}>
        {items.map((p) => (
          <li key={p.n} data-n={p.n} className={cn(sel === p.n && "sel", hot === p.n && "hot")}>
            <ToggleGroupItem
              value={String(p.n)}
              className="row"
              aria-controls={`more-${p.n}`}
              onMouseEnter={() => setHot(p.n)}
              onMouseLeave={() => setHot(0)}
            >
              <span className="disc" aria-hidden="true">
                {p.n}
              </span>
              <b>{p.name}</b>
              {p.key ? <Kbd>{p.key}</Kbd> : null}
            </ToggleGroupItem>
            <div className="more" id={`more-${p.n}`}>
              <p>{p.body}</p>
              <Button variant="outline" size="sm" className="try" onClick={() => run(p)}>
                {p.tryLabel}
              </Button>
              {p.mshot ? (
                <span className={cn("m-shot crop", p.mshot.slim && "slim")} style={cropVars(p.mshot.shot, p.mshot.rect)}>
                  <img src={p.mshot.shot.src} {...px(p.mshot.shot)} loading="lazy" decoding="async" alt={p.mshot.alt} />
                </span>
              ) : null}
            </div>
          </li>
        ))}
      </ol>
    )
  }

  return (
    <>
      <div className="intro">
        {say}
        <ToggleGroup
          className="parts"
          aria-label="画面の見方"
          orientation="vertical"
          value={[String(sel)]}
          // 押した行をもう 1 度押しても、選んだままにする（どれか 1 つの説明が、いつも開いている）
          onValueChange={(v) => {
            if (v.length) setSel(Number(v[0]))
          }}
        >
          <div className="lh">
            <h2>画面の見方</h2>
            <p>
              <span className="w">番号は、図の印と同じです。</span>
              <span className="n">番号は、下の 2 枚の図の印と同じです。</span>
            </p>
          </div>
          {legend("a")}
          {legend("b")}
          {legend("c")}
        </ToggleGroup>
      </div>

      <figure className={cn("fig", acted && "acted")} id="fig-a" style={phoneVars}>
        <div className="plate">
          {/* data-live は、動く画面を重ねる箱の印（値はテーマ。下絵の live.js と同じ書き方）。検査の道具（design/tools/livecheck.mjs・
              liveresize.mjs・shots.mjs --live）が、この印で箱を見つける */}
          <div className={cn("screen", live && "is-live")} id="screen" ref={boxRef} data-live={LIVE_THEME}>
            <picture>
              <source media="(max-width: 800px)" srcSet={SHOTS.phoneFig.src} {...px(SHOTS.phoneFig)} />
              <img id="shot" src={shot.shot.src} {...px(SHOTS.fig)} fetchPriority="high" alt={shot.alt} />
            </picture>
            {frameOn ? (
              <iframe
                ref={frameRef}
                src={LIVE_SRC}
                title="Jade の体験版。ここで操作できます"
                width={FIG_W}
                height={FIG_H}
                tabIndex={live ? 0 : -1}
                aria-hidden={live ? undefined : true}
                onLoad={onFrameLoad}
              />
            ) : null}
          </div>
          <Marks parts={PARTS} pick={(p) => p.mark} w={FIG_W} h={FIG_H} sel={sel} hot={hot} onPick={setSel} onHot={setHot} phone={PHONE_RECT} />
        </div>
        <figcaption className="cap">
          <b>図 1</b>
          {live ? (
            <span>
              ブラウザー用の体験版です。見た目は、配っている Jade に合わせてあります。<span className="ph">左の一覧の</span>ボタンでも動きます。
              {/* 本文の中の Tab は、配っている Jade と同じく字下げなので、外へ出る方法を書く（WCAG 2.1.2。livefocus.mjs が見る）。
                  図 1 にフォーカスがある時だけ出す形にはしない。Chromium では、iframe の中にフォーカスがあると、外の :focus-within も
                  focusin も効かない。いつも出しておけば、読み上げでも読める（DESIGN.md 4.1） */}
              本文の中の<span className="ph"><Kbd>Tab</Kbd> は</span>字下げです。外へ出るときは、<span className="ph"><Kbd>Esc</Kbd> を押してから</span>
              <span className="ph"><Kbd>Tab</Kbd> を押します。</span>
            </span>
          ) : (
            <span>
              配っている Jade の画面です（テーマは<span className="ph">「Solarized Osaka」</span>）。
              <span className="wide">幅の広い画面では、ブラウザー用の体験版を、この場で動かせます。</span>
            </span>
          )}
          <Button variant="secondary" size="xs" id="reset" hidden={!acted} onClick={() => restore()}>
            初めの画面に戻す
          </Button>
        </figcaption>
      </figure>

      <figure className="fig" id="fig-b" style={{ "--sw": SIDE_RECT.w } as CSSProperties}>
        <div className="plate">
          <div className="screen crop" style={cropVars(SHOTS.phoneSide, SIDE_RECT)}>
            <img
              src={SHOTS.phoneSide.src}
              {...px(SHOTS.phoneSide)}
              loading="lazy"
              decoding="async"
              alt="Jade のサイドバー。上から、設定の歯車、検索の欄、フォルダとメモの一覧、ステータス、タグ"
            />
          </div>
          <Marks
            parts={PARTS.filter((p) => p.side)}
            pick={(p) => p.side && { ...p.side, x: p.side.x - SIDE_RECT.x, y: p.side.y - SIDE_RECT.y }}
            w={SIDE_RECT.w}
            h={SIDE_RECT.h}
            sel={sel}
            hot={hot}
            onPick={setSel}
            onHot={setHot}
          />
        </div>
        <figcaption className="cap">
          <b>図 1 の続き</b>
          <span>左のサイドバーです。</span>
        </figcaption>
      </figure>
    </>
  )
}
