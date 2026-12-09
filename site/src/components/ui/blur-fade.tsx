"use client"

// 画面に入ったときに、中身が 8px 上がりながら現れる（1 回だけ）。
// 元は Magic UI の Blur Fade（npx shadcn add @magicui/blur-fade）。次を変えた（DESIGN.md 5 章の表: ぼかし 0、動かす距離 8px まで、1 回）:
//   1. ぼかしは付けない（blur の引数を外した）。動かす距離は 8px まで。
//   2. HTML には、見えている形で書く。JavaScript が無いとき・動きを減らす設定のとき・撮影（?still）のときは、そのまま見える
//      （Magic UI の元の形は、初めに透明で描くので、JavaScript が無いと何も見えない）。
//      動かすのは、組み立てた（hydrate した）ときに、まだ画面の下にある物だけ。見えている物を、いったん消して出し直すことはしない。
//   3. 動かすかどうかは、<html> の motion-ok で決める（<head> のスクリプトが、動きを減らす設定と ?still を見て付ける。src/pages/index.astro）。
import { useEffect, useRef, useState, type ReactNode } from "react"
import { motion, useInView, useReducedMotion } from "motion/react"

interface BlurFadeProps {
  children: ReactNode
  className?: string
  /** 動く時間（秒） */
  duration?: number
  /** 画面に入ってから動き出すまで（秒） */
  delay?: number
  /** 動かす距離（px）。8 まで */
  offset?: number
}

export function BlurFade({ children, className, duration = 0.4, delay = 0, offset = 8 }: BlurFadeProps) {
  const ref = useRef<HTMLDivElement>(null)
  const inView = useInView(ref, { once: true, margin: "0px 0px -50px 0px" })
  const reduced = useReducedMotion()
  // 組み立てた時に画面の下にあったか（あった物だけ、隠してから出す）
  const [armed, setArmed] = useState(false)

  useEffect(() => {
    const el = ref.current
    if (!el || reduced || !document.documentElement.classList.contains("motion-ok")) return
    if (el.getBoundingClientRect().top > window.innerHeight) setArmed(true)
  }, [reduced])

  const hidden = armed && !inView
  const dy = Math.min(offset, 8)
  return (
    <motion.div
      ref={ref}
      className={className}
      initial={false}
      animate={hidden ? { opacity: 0, y: dy } : { opacity: 1, y: 0 }}
      transition={hidden ? { duration: 0 } : { duration, delay: 0.04 + delay, ease: "easeOut" }}
    >
      {children}
    </motion.div>
  )
}
