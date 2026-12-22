// 最初の節の体験版: Rust 版の画面の絵と、その上に重ねる動く画面、その下の「試す」の行と説明。
// 部品は shadcn/ui（「試す」の行は ToggleGroup、右の端のボタンは Button、キーは Kbd）。操作の表は src/data/figure.tsx。
//
// 動く画面: マウスのある画面で、絵の枠が 700px 以上のときは、絵の上に動く画面（/demo/<印>/app/index.html）を、絵と同じ大きさ（1128×888）で組んで重ねる。
// 中の操作は window.jadeDemo の run(操作の名前)・reset() だけで行い、中の部品の名前（セレクター）は、このページに書かない（site/demo/control.js）。
// 動く画面が無い・読めない・動かせないときと、幅の狭い画面では、絵のまま。「試す」のボタンは、絵を、その操作の後の Rust 版の絵に替える。
// 動く画面をじかに触ったら、「初めの画面に戻す」を出し、「試す」の選んだ状態を消す。「初めの画面に戻す」で、初めの画面と、
// 何も選んでいない「試す」の行に戻る。
//
// 自動の再生（2026-12-12、ユーザーの指示「Inkdrop のような動きのあるページ。ユーザーがアプリを操作したら止まる感じで」）:
// 動く画面の準備ができたら、台本（src/data/figure.tsx の SCRIPT）どおりに、場面を順に見せて繰り返す。場面は窓口の play で、
// フォーカスを取らずに行う（control.js の quietly。DESIGN.md 4.1「自分からフォーカスを取らない」）。今の場面の「試す」のボタンは押した状態にする。
// 止める物: 動く画面をじかに触る（押す・キー・ホイール。isTrusted のものだけ）・Tab などで中にフォーカスが入る・「試す」を押す・「再生を止める」。
// 止めた後と、見る人が手を出した後（動く画面の準備の前でも、「初めの画面に戻す」の後でも）は、勝手には動き出さない（「初めの画面に戻す」の所が「もう一度再生」になり、押すとまた動く）。動きを減らす設定（prefers-reduced-motion）と
// 撮影（?still）では動かさない（<html> の motion-ok が無い）。体験版が画面の外にある間と、タブが隠れている間は、次の場面へ進まない
import { useCallback, useEffect, useRef, useState, type CSSProperties } from "react"
import { cn } from "cn"
import { Button } from "@/components/ui/button"
import { Kbd } from "@/components/ui/kbd"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import { FIG_ALT, PARTS, PHONE_RECT, SCRIPT, type Op, type Part, type Scene } from "@/data/figure"
import { DARK, FIG_H, FIG_W, SHOTS, px, type Shot } from "@/data/shots"

/** 動く画面の窓口（site/demo/control.js の window.jadeDemo）。play・halt（自動の再生用）は、2026-12-12 より前の窓口に無い。
 *  見る人のブラウザーに古い control.js が残っていると、それを読むことがある（2026-12-12、本番で halt が無いという誤りが出た）ので、
 *  無い物として扱える形にする。無い時は、自動の再生をしない（「試す」は run・reset で動く） */
interface JadeDemo {
  ready: Promise<void>
  ops: string[]
  run(op: string): Promise<void>
  reset(): void
  play?(scene: Exclude<Scene, null>): Promise<void>
  halt?(): void
}

/** 自動の再生の状態。off … まだ動かしていない（動きを減らす設定・撮影・準備の前）。on … 動いている（見えない間は、次の場面へ進まずに待つ）。
 *  done … 止めた（触った・「試す」・「再生を止める」）。done から勝手に on へは戻さない（「もう一度再生」を押した時だけ） */
type Play = "off" | "on" | "done"

/** 「初めの画面に戻す」の所に出す字。状態ごとに 1 つを出す（どれを出しても、ボタンの幅はいちばん長い字の幅のまま。ボタンの行が折れ直さない） */
const SLOT = {
  stop: "再生を止める",
  reset: "初めの画面に戻す",
  replay: "もう一度再生",
  play: "再生する",
} as const
type SlotKey = keyof typeof SLOT

/** 体験版の枠が、これだけ画面に入っていれば「見えている」とする（入っていない間は、次の場面へ進まない） */
const VISIBLE_RATIO = 0.2
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms))

/** 動く画面を重ねる、絵の枠の幅の下限（これより狭いと、アプリの字が読めない） */
const LIVE_MIN = 700
/** 動く画面のテーマ。見る人の明暗に合わせる（絵と同じ。<source media>） */
type LiveTheme = "stone-light" | "stone-dark"
/** 動く画面の場所。テーマは住所の ?theme= で渡す。
 *  置き場所 /demo/<中身の印>/ は、ビルドが決める（astro.config.mjs の DEMO_BASE。中身が変われば URL が変わり、ブラウザーに残った古い物を読まない） */
const liveSrc = (theme: LiveTheme) => `${import.meta.env.PUBLIC_DEMO_BASE}app/index.html?theme=${theme}`
/** 「試す」を押してから、動く画面の準備（読み込み・読み直し）を待つ長さの上限。戻しの読み直しと、読み込みの待ちを合わせてこの長さ
 *  （これを過ぎたら、操作の後の絵に替える） */
const RELOAD_LIMIT = 15000

/** 準備の待ちが上限を過ぎて、絵に替えた後の、動く画面の状態。
 *  waiting … まだ読み込んでいる。op は、今見せている絵の操作（null は初めの絵）
 *  parked  … 読み終えたが、見せているのは操作の後の絵なので、重ねずに置いてある（動く画面は初めの画面のまま）。
 *             次に押した時か、「初めの画面に戻す」で重ねる。読み終えた時に、見えない動く画面で操作をさせて重ねる形は取らない。
 *             窓口の run は、中の本文にフォーカスを置くので（control.js の startFocus）、押してから何十秒も後に、
 *             外のページのフォーカスを取ってしまう（DESIGN.md 4.1「自分からフォーカスを取らない」） */
type Late = { kind: "waiting"; op: Op | null } | { kind: "parked" }

/** 幅の狭い画面の絵の切り抜き（page.css の 800px 以下の #demo・#screen）。--pw は、絵の幅の上限（撮った大きさより大きくしない） */
const phoneVars = {
  "--piw": SHOTS.phoneFig.w,
  "--px": PHONE_RECT.x,
  "--py": PHONE_RECT.y,
  "--pw-n": PHONE_RECT.w,
  "--ph-n": PHONE_RECT.h,
  "--pw": `${PHONE_RECT.w}px`,
} as CSSProperties

export default function FigureGuide() {
  /** 「試す」で選んだ部品（初めは何も選ばない） */
  const [sel, setSel] = useState<Op | null>(null)
  const [acted, setActed] = useState(false)
  const [shot, setShot] = useState<{ shot: Shot; alt: string }>({ shot: SHOTS.fig, alt: FIG_ALT })
  /** 動く画面を読み込んだか（1 度読んだら外さない。狭めたときは隠すだけ） */
  const [frameOn, setFrameOn] = useState(false)
  /** 動く画面の jadeDemo.ready が済んだか */
  const [ready, setReady] = useState(false)
  /** 絵の枠が、動く画面を出せる幅か */
  const [wide, setWide] = useState(false)
  const live = frameOn && ready && wide
  /** 動く画面のテーマ。サーバーで書き出す HTML は明るい方で、組み立てた時に見る人の明暗に替える */
  const [theme, setTheme] = useState<LiveTheme>("stone-light")
  /** 動く画面を読めない・動かせないと分かったか（分かったら、準備を待たずに絵に替える） */
  const gaveUp = useRef(false)
  /** 準備の待ちが上限を過ぎた後か（Late）。null なら、過ぎていない */
  const late = useRef<Late | null>(null)

  const boxRef = useRef<HTMLDivElement>(null)
  const frameRef = useRef<HTMLIFrameElement>(null)
  const triesRef = useRef<HTMLDivElement>(null)
  const apiRef = useRef<JadeDemo | null>(null)
  // 非同期の手（run・restore）は、描いた時点の値ではなく、今の値を見る
  const liveRef = useRef(false)
  liveRef.current = live
  /** 動く画面を読み込んでいる途中か（重ねる幅で、まだ準備ができていない。動かせないと分かった後は、gaveUp で見分ける） */
  const loadingRef = useRef(false)
  loadingRef.current = frameOn && !ready && wide
  const actedRef = useRef(false)
  actedRef.current = acted
  const reloadWaiters = useRef<(() => void)[]>([])
  /** 「試す」を押した回数。準備を待っている間に別のボタンが押されたら、前の操作はしない */
  const runSeq = useRef(0)
  /** 自動の再生の状態（Play）。非同期の手は playRef を見る */
  const [play, setPlayState] = useState<Play>("off")
  const playRef = useRef<Play>("off")
  const setPlay = useCallback((p: Play) => {
    playRef.current = p
    setPlayState(p)
  }, [])
  /** 自動の再生の回。止めるたびに増やす（前の回の手は、これが替わったのを見て抜ける） */
  const autoSeq = useRef(0)
  /** 動く画面が、初めの画面から動いているか（自動の再生の場面・「試す」・じかに触った）。戻すと false */
  const dirty = useRef(false)
  /** 見る人が手を出したか（「試す」・じかに触った・中にフォーカスが入った）。1 度立てたら下ろさない。立った後は、準備ができても
   *  自動の再生を勝手に始めない。dirty と acted は戻すと下りるので、準備の前に「試す」を押してから戻すと、読み直しの後に始まっていた
   *  （2026-12-12 のレビュー。design/tools/autoplay.mjs の「準備の前」） */
  const handsOn = useRef(false)
  /** 今の動く画面で、見る人が触ったか（押した・中にフォーカスが入った）。触ると、中の holdFocus が解け、窓口の play が断るので、
   *  再生の前に読み直す。読み込むたびに false（読み直した画面は、また触る前の形）。Tab で入っただけなら初めの画面のままなので、
   *  dirty では見分けられない（入って止めた後の「もう一度再生」が何も動かさなかった。autoplay.mjs の「入って再生」） */
  const woke = useRef(false)
  /** 体験版の枠が画面に入っているか（VISIBLE_RATIO） */
  const visRef = useRef(false)
  /** 動く画面を読めない・動かせないと分かったか（gaveUp を描く側に知らせる。「再生する」を出さない） */
  const [dead, setDead] = useState(false)
  /** 動く画面の窓口に、自動の再生の手（play・halt）があるか。無ければ、再生を始めず、「再生する」なども出さない */
  const [canAuto, setCanAuto] = useState(true)

  // 枠の幅を見て、動く画面の縮め方（--s）と、出せる幅かを決める。?still（撮影）と、マウスの無い画面では読み込まない。
  // 縮め方は幅だけで決める（画面の高さに合わせて縮めない。等倍の 1128px までは、枠の幅がそのまま絵の幅）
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

  // 見る人の明暗（prefers-color-scheme）に合わせる。見ている間に替わったら、動く画面を新しいテーマで読み直す（初めの画面に戻る。
  // 絵は <source media> が自分で替わる）
  useEffect(() => {
    const dark = matchMedia(DARK)
    const follow = () => setTheme(dark.matches ? "stone-dark" : "stone-light")
    follow()
    const change = () => {
      stopAuto()
      runSeq.current++
      dirty.current = false
      late.current = null
      setReady(false)
      setActed(false)
      setSel(null)
      setShot({ shot: SHOTS.fig, alt: FIG_ALT })
      follow()
    }
    dark.addEventListener("change", change)
    return () => dark.removeEventListener("change", change)
  }, [])

  // 体験版の枠が画面に入っているかを見る（自動の再生は、入っていない間は次の場面へ進まない）
  useEffect(() => {
    const box = boxRef.current
    if (!box || !("IntersectionObserver" in window)) return
    const io = new IntersectionObserver(([e]) => (visRef.current = e.isIntersecting && e.intersectionRatio >= VISIBLE_RATIO), {
      threshold: [0, VISIBLE_RATIO, 0.5, 1],
    })
    io.observe(box)
    return () => io.disconnect()
  }, [])

  // 自動の再生を止める。字を打つ場面の途中なら、そこで止める（halt）。初めの画面から動いていれば、「初めの画面に戻す」を出す。
  // 今の場面のボタンの押した状態は残す（見えている画面は、その場面のまま）
  const stopAuto = useCallback(() => {
    if (playRef.current !== "on") return
    autoSeq.current++
    apiRef.current?.halt?.()
    setPlay("done")
    if (dirty.current) setActed(true)
  }, [setPlay])

  // じかに触ったら、自動の再生を止め、「初めの画面に戻す」を出し、「試す」の選んだ状態を消す（触った後の画面は、押したボタンの場面ではないので）。
  // 窓口（control.js）が操作のために送る mousedown などは isTrusted でないので、ここには数えない
  const touched = useCallback(
    (e: Event) => {
      if (!e.isTrusted) return
      handsOn.current = true
      woke.current = true
      stopAuto()
      dirty.current = true
      setActed(true)
      setSel(null)
    },
    [stopAuto]
  )
  // 中にフォーカスが入ったら（Tab で入った・押した）、自動の再生を止める。自動の再生はフォーカスを取らないので、入ったのは見る人の手。
  // 選んだ状態は消さない（「試す」で動かす時も、窓口の run が本文にフォーカスを置く）
  const focusedIn = useCallback(
    (e: Event) => {
      if (!e.isTrusted) return
      handsOn.current = true
      woke.current = true
      stopAuto()
    },
    [stopAuto]
  )

  // 読み直し・読み込みの準備を、deadline（Date.now() の値）まで待つ。準備ができるか、動かせないと分かったら true、時間切れなら false
  const waitReady = useCallback(
    (deadline: number) =>
      new Promise<boolean>((resolve) => {
        const timer = setTimeout(() => resolve(false), Math.max(0, deadline - Date.now()))
        reloadWaiters.current.push(() => {
          clearTimeout(timer)
          resolve(true)
        })
      }),
    []
  )

  // 動く画面を読み終えたら（読み直しの後も）、窓口ができるのを待って、重ねる
  const onFrameLoad = useCallback(async () => {
    woke.current = false
    const win = frameRef.current?.contentWindow as (Window & { jadeDemo?: JadeDemo }) | null | undefined
    const api = win?.jadeDemo
    // 動かせないときは、準備を待っている restore・run をすぐ起こす（run は絵に替える）
    const giveUp = () => {
      gaveUp.current = true
      setDead(true)
      stopAuto()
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
    const auto = typeof api.play === "function" && typeof api.halt === "function"
    if (!auto) console.warn("動く画面の窓口に play・halt が無い（古い窓口）ので、自動の再生はしません")
    setCanAuto(auto)
    // じかに触ったら、「初めの画面に戻す」を出し、選んだ状態を消す（キーで操作したときも、マウスで押したときも）
    win.document.addEventListener("pointerdown", touched, true)
    win.document.addEventListener("keydown", touched, true)
    win.document.addEventListener("wheel", touched, { capture: true, passive: true })
    win.document.addEventListener("focusin", focusedIn, true)
    // 待ちが切れて、操作の後の絵を見せている間に読み終えたら、初めの画面のままの動く画面を重ねずに置いておく（Late の parked）
    if (late.current?.kind === "waiting" && late.current.op) {
      late.current = { kind: "parked" }
      return
    }
    late.current = null
    setReady(true)
  }, [touched, focusedIn, stopAuto])

  // 読み直しを待っている restore は、ready が描き終わってから起こす。setReady の直後に起こすと、続く run が描き直す前の
  // liveRef（false）を見て、動く画面を動かさずに、下の絵だけを替えていた（2026-12-08、design/tools/c-acts.mjs site の 2〜7 で落ちた）
  useEffect(() => {
    if (ready) reloadWaiters.current.splice(0).forEach((f) => f())
  }, [ready])

  // 初めの画面に戻す。動く画面は読み直す（読み直している間は、同じ見た目の初めの絵が出ている）。「試す」の選んだ状態は、呼ぶ側が決める。
  // 待つのは deadline まで（run から呼ぶ時は、押した時から数えた上限。続く読み込みの待ちと合わせて RELOAD_LIMIT）
  const restore = useCallback(
    async (deadline = Date.now() + RELOAD_LIMIT) => {
      setActed(false)
      dirty.current = false
      setShot({ shot: SHOTS.fig, alt: FIG_ALT })
      // 置いてあった動く画面は、初めの画面のままなので、読み直さずに重ねる
      if (late.current?.kind === "parked") {
        late.current = null
        const done = waitReady(deadline)
        setReady(true)
        await done
        return
      }
      // 読み込みの途中なら、読み終えた時に、初めの画面のまま重ねてよい（今の絵も初めの絵）
      if (late.current) late.current = { kind: "waiting", op: null }
      const api = apiRef.current
      if (!liveRef.current || !api) return
      setReady(false)
      const done = waitReady(deadline)
      api.reset()
      if (!(await done) && !gaveUp.current) late.current = { kind: "waiting", op: null }
    },
    [waitReady]
  )

  // 「試す」のボタン: 動く画面があれば、その操作をさせる。無ければ・できなければ、操作の後の絵に替える。
  // 動く画面を読み込んでいる途中に押されたら、準備ができるのを待ってから、動く画面でその操作をする（上限を過ぎたら絵に替える）。
  // 待たずに絵を替えると、その後で、初めの画面のままの動く画面が上に重なり、押したボタンと画面が食い違った（レビューの指摘）。
  // 上限は、押した時から数える（戻しの読み直しと読み込みの待ちを合わせて RELOAD_LIMIT。別々に数えて、30 秒待っていた）。
  // 上限を過ぎた後は、読み終えるまで待たずに絵に替え、読み終えても重ねない（Late。2026-12-11、design/tools/c-acts.mjs の「時間切れ」）
  const run = useCallback(
    async (p: Part) => {
      // 「試す」を押したら、自動の再生は止める（押した操作を見せる）。準備の前に押した時も、後から勝手に始めない
      handsOn.current = true
      stopAuto()
      const seq = ++runSeq.current
      const deadline = Date.now() + RELOAD_LIMIT
      setSel(p.op)
      // 自動の再生の場面の途中でも、初めの画面に戻してから動かす（窓口の run は、初めの画面から 1 手動かす前提）
      if (dirty.current || actedRef.current || late.current?.kind === "parked") await restore(deadline)
      setActed(true)
      dirty.current = true
      // 「試す」は体験版の下にあるので、低い画面では、押した時に体験版の上の方が画面の外にある。上の端が見える所まで送る
      if ((boxRef.current?.getBoundingClientRect().top ?? 0) < 0) boxRef.current?.scrollIntoView({ block: "start" })
      if (loadingRef.current && !gaveUp.current && !late.current) await waitReady(deadline)
      // 待っている間に、別のボタンか「初めの画面に戻す」が押された
      if (seq !== runSeq.current) return
      const api = apiRef.current
      if (liveRef.current && api) {
        try {
          await api.run(p.op)
          return
        } catch (e) {
          console.warn(`動く画面で「${p.op}」ができないので、絵に替えます:`, e)
          gaveUp.current = true
          setReady(false)
        }
      }
      // 読み込みの途中なら、読み終えた時に、この絵と食い違う動く画面を重ねない
      if (loadingRef.current && !gaveUp.current) late.current = { kind: "waiting", op: p.op }
      setShot({ shot: p.shot, alt: p.shotAlt })
    },
    [restore, waitReady, stopAuto]
  )

  // 「初めの画面に戻す」。押したボタンは、字が「もう一度再生」（動く画面が無ければ隠す）に替わるだけなので、フォーカスはそのまま置く
  // （2026-12-11 までは、ボタンが消えるので、フォーカスを「試す」の最初のボタンへ移していた）。隠れる時は、「試す」の最初のボタンへ移す
  const reset = useCallback(() => {
    runSeq.current++
    setSel(null)
    void restore()
  }, [restore])

  // 自動の再生。台本（SCRIPT）の場面を順に見せて、最後まで行ったら初めに戻って繰り返す。止める（stopAuto）と、autoSeq が替わって抜ける。
  // 場面へ進む前に、体験版が見えていて、タブが前にあり、動く画面が出ている（live）のを待つ（gate）
  const startAuto = useCallback(async () => {
    const seq = ++autoSeq.current
    const alive = () => seq === autoSeq.current
    const gate = async () => {
      while (alive() && !(visRef.current && !document.hidden && liveRef.current)) await sleep(200)
      return alive()
    }
    setPlay("on")
    setActed(false)
    for (let i = 0; ; i = (i + 1) % SCRIPT.length) {
      const { scene, hold } = SCRIPT[i]
      if (!(await gate())) return
      // 前の場面から、初めの画面に戻す（動く画面を読み直す）。見る人が触った画面も、窓口の play が断るので読み直す（woke）
      if (dirty.current || woke.current) {
        await restore()
        if (!(await gate())) return
      }
      setSel(scene && scene !== "type" ? scene : null)
      if (scene) {
        const api = apiRef.current
        dirty.current = true
        try {
          if (!api?.play) throw new Error("動く画面の窓口に play が無い")
          await api.play(scene)
        } catch (e) {
          if (alive()) {
            console.warn(`自動の再生で「${scene}」ができないので、止めます:`, e)
            stopAuto()
          }
          return
        }
      }
      // 見せる長さ。止めたら、待たずに抜ける
      for (let t = 0; t < hold; t += 100) {
        if (!alive()) return
        await sleep(100)
      }
    }
  }, [restore, setPlay, stopAuto])

  // 動く画面の準備ができたら、自動の再生を始める（1 度だけ。見る人が手を出した後（handsOn。戻した後も）・動きを減らす設定と撮影・
  // 窓口に play・halt が無い時では始めない）
  useEffect(() => {
    if (!live || !canAuto || playRef.current !== "off" || handsOn.current) return
    if (!document.documentElement.classList.contains("motion-ok")) return
    void startAuto()
  }, [live, canAuto, startAuto])

  // 「初めの画面に戻す」の所の字と、押した時の手。動く画面を出す幅で、動かせる時は、再生を始める・止める手も置く
  const canPlay = frameOn && wide && !dead && canAuto
  const slot: SlotKey | null = play === "on" ? "stop" : acted ? "reset" : canPlay ? (play === "done" ? "replay" : "play") : null
  const onSlot = useCallback(() => {
    if (playRef.current === "on") stopAuto()
    else if (actedRef.current) reset()
    else void startAuto()
  }, [stopAuto, reset, startAuto])
  // 字が無くなって隠れる時（動く画面が無い形で戻した時）は、フォーカスを「試す」の最初のボタンへ移す（body に落とさない）
  const slotRef = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    if (!slot && document.activeElement === slotRef.current) triesRef.current?.querySelector<HTMLElement>(".try")?.focus({ preventScroll: true })
  }, [slot])

  return (
    <>
      <figure className={cn("demo", acted && "acted")} id="demo" style={phoneVars}>
        {/* data-live は、動く画面を重ねる箱の印（値はテーマ。下絵の live.js と同じ書き方）。検査の道具（design/tools/livecheck.mjs・
            liveresize.mjs・shots.mjs --live）が、この印で箱を見つける */}
        <div className={cn("screen", live && "is-live")} id="screen" ref={boxRef} data-live={theme}>
          <picture>
            <source media={`(max-width: 800px) and ${DARK}`} srcSet={SHOTS.phoneFig.src} {...px(SHOTS.phoneFig)} />
            <source media="(max-width: 800px)" srcSet={SHOTS.phoneFig.light} {...px(SHOTS.phoneFig)} />
            <source media={DARK} srcSet={shot.shot.src} {...px(SHOTS.fig)} />
            <img id="shot" src={shot.shot.light} {...px(SHOTS.fig)} fetchPriority="high" alt={shot.alt} />
          </picture>
          {frameOn ? (
            <iframe
              ref={frameRef}
              src={liveSrc(theme)}
              title="Jade の体験版。ここで操作できます"
              width={FIG_W}
              height={FIG_H}
              tabIndex={live ? 0 : -1}
              aria-hidden={live ? undefined : true}
              onLoad={onFrameLoad}
            />
          ) : null}
        </div>
      </figure>
      {/* 「試す」の行。押すと、体験版がその操作をする（動く画面が無ければ、操作の後の絵に替わる）。見た目は文のリンクと同じで、選んだ物は
          押したままに見せる（aria-pressed）。幅の狭い画面では出さない（page.css） */}
      <div className="tries" ref={triesRef}>
        <span className="tries-h" id="tries-h">
          {live ? "この画面は動かせます。" : "画面の例"}
        </span>
        <ToggleGroup
          className="try-btns"
          aria-labelledby="tries-h"
          value={sel ? [sel] : []}
          // 選ぶのは run が決める（押したボタンをもう 1 度押しても、選んだまま、操作をやり直す）
          onValueChange={() => {}}
        >
          {PARTS.map((p) => (
            <ToggleGroupItem key={p.op} value={p.op} data-op={p.op} className="try" onClick={() => run(p)}>
              {p.try}
            </ToggleGroupItem>
          ))}
        </ToggleGroup>
        {/* 状態ごとに字が替わる 1 つのボタン（SLOT）: 再生の間は「再生を止める」、操作した後は「初めの画面に戻す」、止めて初めの画面なら
            「もう一度再生」、まだ動かしていなければ「再生する」。字は全部を重ねて置き、今の 1 つだけを見せる（ボタンの幅は、いちばん長い字の幅の
            まま。page.css の #reset .slot）。見せない字は aria-hidden なので、読み上げの名前は見えている字だけ。
            字が無い時（撮影・動く画面を出さない幅で、操作の前）は隠すが、場所は取っておく（#reset[data-off]。出し入れで、ボタンの行が折れ直さない）。
            hidden 属性は使わない。Tailwind の preflight の [hidden] { display: none !important } が層の中にあり、層の外の display に勝つので、
            場所が消えて、幅 1040・1100px で押すとボタンが 2 行に折れ、体験版が下がった（2026-12-11、design/tools/figfit.mjs が見る） */}
        <Button ref={slotRef} variant="secondary" size="xs" id="reset" data-off={slot ? undefined : ""} onClick={onSlot}>
          <span className="slot">
            {(Object.keys(SLOT) as SlotKey[]).map((k) => (
              <span key={k} data-on={k === slot ? "" : undefined} aria-hidden={k === slot ? undefined : true}>
                {SLOT[k]}
              </span>
            ))}
          </span>
        </Button>
      </div>
      {/* 体験版の本文の中の Tab は、配っている Jade と同じく字下げなので、外へ出る方法を書く（WCAG 2.1.2。livefocus.mjs が見る）。
          体験版にフォーカスがある時だけ出す形にはしない。Chromium では、iframe の中にフォーカスがあると、外の :focus-within も focusin も
          効かない。動く画面を出さない時は、幅の広い画面で動かせることを書く（狭い幅でこそ要る） */}
      <p className="cap">
        {live ? (
          <span className="st">
            ブラウザー用の体験版です。本文の中から<span className="ph"><Kbd>Tab</Kbd> で</span>出るときは、先に <span className="ph"><Kbd>Esc</Kbd> を押します。</span>
          </span>
        ) : (
          <span className="st">
            配っている Jade の画面です。<span className="ph">幅の広い画面では、</span>この場で<span className="ph">動かせます。</span>
          </span>
        )}
      </p>
    </>
  )
}
