// 「コマンドプロンプトと Jade」の節（2026-12-12、ユーザーの指示「左にコマンドプロンプトでのテキスト、右に Jade の左ペインとアウトラインを
// 閉じた状態でのマークダウンでの見た目」）。左のコマンドプロンプトで、コマンドを 1 字ずつ打ち、出る字を行ごとに出す。echo が作業メモ.md に
// 1 行足すたびに、右の Jade の絵を、その行を足した所の絵に替える（Jade がファイルを読み直す 0.4 秒を待つ。help.md「外部での変更」）。
// 台本は src/data/cmd.ts、右の絵は Rust 版で本当に読み直させて撮った物（site/shots-src/take.mjs）。
//
// HTML には、終わりの形（全部のコマンドと出る字、右は全部の行の絵）を初めから書く。JavaScript が無い時・動きを減らす設定・撮影（?still）では、
// そのまま（<html> の motion-ok が無い）。動かす時は、組み立てた時に初めの形にして、節が画面に半分入ったら（節が画面より高い時は、画面の高さの半分が節で埋まったら）1 回だけ動かす。
// まだ出していない字と行は visibility で隠す（場所は取ったまま。打っている間に、行の折れ方と窓の高さが変わらない）。
// カーソルの点滅は、動いている間と、終えてから 5 秒だけ（点滅が 5 秒より長く続かない。WCAG 2.2.2）
import { useEffect, useRef, useState } from "react"
import { CMD_STEPS as STEPS_JA, CMD_STEPS_EN, PROMPT } from "@/data/cmd"
import { CMD_SHOTS as SHOTS_JA, CMD_SHOTS_EN, DARK, px } from "@/data/shots"

/** どこまで出したか。step はコマンドの番号（CMD_STEPS.length は、全部を終えて次のプロンプトが出た所）、chars は打った字の数、
 *  out は出した行の数（-1 は、まだ Enter を押していない）。shot は右の絵の番号 */
interface At {
  step: number
  chars: number
  out: number
  shot: number
}
const END: At = { step: STEPS_JA.length, chars: 0, out: -1, shot: SHOTS_JA.length - 1 } // 台本の数は、どちらの言語も同じ

const TEXT = {
  ja: {
    window: "コマンドプロンプト",
    tab: "コマンド プロンプト",
    end: "Jade の窓。左のペインと情報パネルを閉じ、作業メモを開いている。見出し「今日やること」の下に、チェックリストが 3 行。1 行目はチェック済み、2 行目は「金曜」が太字、3 行目は certbot renew がコード",
    part: (n: number) => `Jade の窓。作業メモの、${n} 行目までが見た目で出ている`,
  },
  en: {
    window: "Command Prompt",
    tab: "Command Prompt",
    end: "Jade with the sidebar and info panel closed, showing the note Work log. Under the heading Today is a checklist of three items: the first is checked, the second has Friday in bold, and the third shows certbot renew as code",
    part: (n: number) => `Jade showing the first ${n} lines of Work log, formatted`,
  },
}
const START: At = { step: 0, chars: 0, out: -1, shot: 0 }

/** 1 字を打つ間・Enter の前・行と行の間・Jade が読み直すまで・次のコマンドまで（ms） */
const CHAR_MS = 55
const ENTER_MS = 280
const LINE_MS = 70
const RELOAD_MS = 400
const NEXT_MS = 700
/** 終えてから、カーソルを点滅させておく長さ（ms） */
const BLINK_AFTER_MS = 5000
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms))

export default function CmdPair({ lang = "ja" }: { lang?: "ja" | "en" }) {
  const CMD_STEPS = lang === "en" ? CMD_STEPS_EN : STEPS_JA
  const CMD_SHOTS = lang === "en" ? CMD_SHOTS_EN : SHOTS_JA
  const t = TEXT[lang]
  const [at, setAt] = useState<At>(END)
  const [blink, setBlink] = useState(false)
  const ref = useRef<HTMLDivElement>(null)

  useEffect(() => {
    const box = ref.current
    if (!box || !document.documentElement.classList.contains("motion-ok") || !("IntersectionObserver" in window)) return
    let alive = true
    setAt(START)
    setBlink(true)
    const play = async () => {
      await sleep(600)
      for (let i = 0; i < CMD_STEPS.length; i++) {
        const { cmd, out, shot } = CMD_STEPS[i]
        const chars = Array.from(cmd).length
        for (let c = 1; c <= chars; c++) {
          if (!alive) return
          setAt((a) => ({ ...a, step: i, chars: c, out: -1 }))
          await sleep(CHAR_MS)
        }
        await sleep(ENTER_MS)
        for (let o = 0; o <= out.length; o++) {
          if (!alive) return
          setAt((a) => ({ ...a, out: o }))
          if (o < out.length) await sleep(LINE_MS)
        }
        if (shot !== undefined) {
          await sleep(RELOAD_MS)
          if (!alive) return
          setAt((a) => ({ ...a, shot }))
        }
        await sleep(NEXT_MS)
        if (!alive) return
        setAt((a) => ({ ...a, step: i + 1, chars: 0, out: -1 }))
      }
      await sleep(BLINK_AFTER_MS)
      if (alive) setBlink(false)
    }
    // 見えている高さが、節の高さと画面の高さの小さい方の半分を超えたら動かす。節の比率（threshold: 0.5）で見ると、節が画面の高さの
    // 2 倍より高い画面（812×375 の横向きのスマホ。幅 980px 未満で窓が縦に積まれる）では、半分が入ることが無く、動き出さなかった
    // （2026-12-12 のレビュー。design/tools/cmdpair.mjs の「低い」）。比率は 5% 刻みで受け、そのたびに高さで決める
    const io = new IntersectionObserver(
      ([e]) => {
        const view = e.rootBounds?.height ?? innerHeight
        if (!e.isIntersecting || e.intersectionRect.height < Math.min(e.boundingClientRect.height, view) / 2) return
        io.disconnect()
        void play()
      },
      { threshold: Array.from({ length: 21 }, (_, i) => i / 20) }
    )
    io.observe(box)
    return () => {
      alive = false
      io.disconnect()
    }
  }, [])

  const cursor = <span className="cur" aria-hidden="true" />
  return (
    <div className="cmdpair" ref={ref} data-blink={blink ? "" : undefined}>
      <div className="cmdwin" role="group" aria-label={t.window}>
        <div className="cmdbar" aria-hidden="true">
          <span className="cmdtab">{t.tab}</span>
          <span className="cmdctl">
            <span className="min" />
            <span className="max" />
            <span className="cls" />
          </span>
        </div>
        <pre className="cmdout">
          {CMD_STEPS.map(({ cmd, out }, i) => {
            const chars = Array.from(cmd)
            const typed = i < at.step ? chars.length : i === at.step ? at.chars : 0
            const entered = i < at.step || (i === at.step && at.out >= 0)
            const shown = i < at.step ? out.length : i === at.step ? Math.max(0, at.out) : 0
            return (
              <span key={i} className="cmdstep">
                <span className="row" data-on={i <= at.step ? "" : undefined}>
                  {PROMPT}
                  <span>{chars.slice(0, typed).join("")}</span>
                  {i === at.step && !entered ? cursor : null}
                  <span className="rest">{chars.slice(typed).join("")}</span>
                </span>
                {out.map((line, k) => (
                  <span key={k} className="row" data-on={entered && k < shown ? "" : undefined}>
                    {line}
                  </span>
                ))}
                {/* コマンドの後の空の行（cmd.exe は、次のプロンプトの前に 1 行空ける） */}
                <span className="row" data-on={i < at.step ? "" : undefined}>
                  {" "}
                </span>
              </span>
            )
          })}
          <span className="row" data-on={at.step >= CMD_STEPS.length ? "" : undefined}>
            {PROMPT}
            {at.step >= CMD_STEPS.length ? cursor : null}
          </span>
        </pre>
      </div>
      <div className="cmdjade">
        {CMD_SHOTS.map((s, n) => (
          <picture key={s.src}>
          <source media={DARK} srcSet={s.src} {...px(s)} />
          <img
            src={s.light}
            {...px(s)}
            loading="lazy"
            data-on={n === at.shot ? "" : undefined}
            aria-hidden={n === at.shot ? undefined : true}
            alt={
              n === at.shot
                ? n === CMD_SHOTS.length - 1
                  ? t.end
                  : t.part(n + 1)
                : ""
            }
          />
          </picture>
        ))}
      </div>
    </div>
  )
}
