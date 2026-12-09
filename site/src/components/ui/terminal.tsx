"use client"

// PowerShell の窓で、コマンドを 1 字ずつ打ち、結果を 1 行ずつ出す。
// 元は Magic UI の Terminal（npx shadcn add @magicui/terminal）。部品の名前と組み方（Terminal の中に TypingAnimation と AnimatedSpan を並べ、
// 画面に入ったら順に動かす）は残し、次を変えた（DESIGN.md 5 章・4.2）:
//   1. 窓の形を、Windows Terminal（PowerShell のタブと、右上の 3 つのボタン）にした。macOS の 3 つの丸は、Windows のアプリの説明に合わない。
//   2. 字と行は、すべて HTML に初めから書いておく。JavaScript が無いとき・動きを減らす設定のとき・撮影（?still）のときは、全部出たまま。
//      動かすときだけ、<html> の motion-ok（<head> の小さなスクリプトが、描く前に付ける）と data-on で、まだ出していない字と行を隠す。
//      隠すのは visibility なので、場所は初めから取ったまま（打っている間に、行の折り返しと窓の高さが変わらない）。
//      Magic UI の元の形は、打った字だけを描き、行を opacity 0 で描くので、JavaScript が無いと何も読めない。
//   3. 行は、前の行の動きの終わりを待たずに、34ms ずつずらして出す（Magic UI の既定の 0.3 秒ずつ待つ形だと、19 行で 6 秒かかる）。
//   4. 画面の幅と高さで、出す行と「-Head」の数が変わる（CSS で隠した字と行）。隠れている物は、待たずに飛ばす。
//   5. 行の現れ方は、motion ではなく page.css の animation で付ける（AnimatedSpan の注）。画面に入ったか・動きを減らす設定かは、
//      Magic UI と同じく motion の useInView・useReducedMotion で見る。
import { Children, createContext, useContext, useEffect, useRef, useState, type ReactNode } from "react"
import { useInView, useReducedMotion } from "motion/react"
import { cn } from "cn"

interface Progress {
  /** 打ち終えた字の数（コマンドの字の通し番号で数える） */
  typed: number
  /** 出し終えた行の数 */
  shown: number
}
const ProgressContext = createContext<Progress>({ typed: 0, shown: 0 })
const LineIndexContext = createContext<number>(-1)

/** 字が描かれているか（CSS の display: none で隠した字・行は、待たずに飛ばす） */
const drawn = (el: Element) => el.getClientRects().length > 0

interface TerminalProps {
  /** 窓の中身を言葉で表した物（窓は絵として読み上げる） */
  label: string
  /** 打つ前に出ている行（プロンプト）と、打つコマンド */
  command: ReactNode
  /** 結果の行（AnimatedSpan を並べる） */
  children: ReactNode
  className?: string
  /** 1 字を打つ間（ms） */
  charMs?: number
  /** 打ち終えてから、結果を出し始めるまで（ms） */
  pauseMs?: number
  /** 行と行の間（ms） */
  lineMs?: number
}

export function Terminal({ label, command, children, className, charMs = 22, pauseMs = 260, lineMs = 34 }: TerminalProps) {
  const ref = useRef<HTMLDivElement>(null)
  const inView = useInView(ref, { amount: 0.6, once: true })
  const reduced = useReducedMotion()
  const [progress, setProgress] = useState<Progress>({ typed: 0, shown: 0 })

  // 動かす準備ができたことを <head> のスクリプトに知らせる（来なければ、スクリプトが隠すのをやめて、全部出す）
  useEffect(() => {
    document.documentElement.classList.add("term-ready")
  }, [])

  useEffect(() => {
    const root = ref.current
    const animate = document.documentElement.classList.contains("motion-ok") && !reduced
    if (!root || !animate || !inView) return
    const chars = Array.from(root.querySelectorAll("[data-ch]"))
    const lines = Array.from(root.querySelectorAll("[data-line]"))
    let timer = 0
    let typed = 0
    let shown = 0
    const typeNext = () => {
      // 描かれていない字（隠した「-Head」の数）は、待たずに飛ばす
      while (typed < chars.length && !drawn(chars[typed])) typed++
      if (typed < chars.length) {
        typed++
        setProgress({ typed, shown })
        timer = window.setTimeout(typeNext, charMs)
      } else {
        setProgress({ typed, shown })
        timer = window.setTimeout(showNext, pauseMs)
      }
    }
    const showNext = () => {
      while (shown < lines.length && !drawn(lines[shown])) shown++
      if (shown < lines.length) {
        shown++
        setProgress({ typed, shown })
        timer = window.setTimeout(showNext, lineMs)
      }
    }
    typeNext()
    return () => window.clearTimeout(timer)
  }, [inView, reduced, charMs, pauseMs, lineMs])

  return (
    <ProgressContext.Provider value={progress}>
      <div ref={ref} data-term="" role="img" aria-label={label} className={cn("term", className)}>
        <div className="tbar" aria-hidden="true">
          <span className="ttab">PowerShell</span>
          <span className="ctl">
            <span>―</span>
            <span>☐</span>
            <span>✕</span>
          </span>
        </div>
        <div className="tout" aria-hidden="true">
          {command}
          {Children.toArray(children).map((child, i) => (
            <LineIndexContext.Provider key={i} value={i}>
              {child}
            </LineIndexContext.Provider>
          ))}
        </div>
      </div>
    </ProgressContext.Provider>
  )
}

/** 打つ字のかたまり。text は 1 字ずつ打つ字、tokens はかたまりの組（色や「折らない」を、まとめて付ける） */
export type Token = { text: string; className?: string } | { tokens: Token[]; className?: string }

/**
 * 1 字ずつ打つコマンド。字の通し番号は、tokens を前から数える（打つ物は、窓に 1 つだけ）。
 * Magic UI の TypingAnimation は文字列を 1 つ受け取るが、ここでは色の違うかたまり（Get-Content・ファイルの名前・-Head）を並べて受け取る
 */
export function TypingAnimation({ tokens, className }: { tokens: Token[]; className?: string }) {
  const { typed } = useContext(ProgressContext)
  let n = 0
  const draw = (list: Token[]): ReactNode[] =>
    list.map((tok, i) => (
      <span key={i} className={tok.className}>
        {"tokens" in tok
          ? draw(tok.tokens)
          : Array.from(tok.text).map((ch, j) => {
              const index = n++
              return (
                <span key={j} data-ch="" data-on={index < typed ? "" : undefined}>
                  {ch}
                </span>
              )
            })}
      </span>
    ))
  return <span className={cn("cmd", className)}>{draw(tokens)}</span>
}

/**
 * 結果の 1 行。出す番が来たら、上から 5px 下りながら現れる（Magic UI の AnimatedSpan と同じ動き。時間は 0.2 秒に縮めた）。
 * 動きは page.css の animation で付ける（隠す・出すを、同じ 1 つの属性 data-on の切り替えで行うため。motion で動かすと、
 * 隠すのをやめる時と、motion が透明から始める時が、別の時になる）
 */
export function AnimatedSpan({ children, className }: { children?: ReactNode; className?: string }) {
  const { shown } = useContext(ProgressContext)
  const index = useContext(LineIndexContext)
  return (
    <span data-line="" data-on={index >= 0 && index < shown ? "" : undefined} className={cn("ln", className)}>
      {children}
    </span>
  )
}
