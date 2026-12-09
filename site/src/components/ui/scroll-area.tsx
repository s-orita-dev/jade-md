import * as React from "react"
import { ScrollArea as ScrollAreaPrimitive } from "@base-ui/react/scroll-area"
import { cn } from "cn"

// 横に送る枠。shadcn/ui の ScrollArea に、次の 3 つを足した:
//   orientation … 送る向き（既定の縦の棒だけでは、横に送る絵に使えない）
//   label       … 枠の名前。送れるときは枠にフォーカスが入り、矢印のキーで送れる（Base UI が tabIndex を付ける）ので、何の枠かを読み上げる
//   hint        … 棒の横に出す言葉（「横に送れます」）。送れるときだけ出す
// 棒は 3px の線で、今見えている範囲を示す（下絵 C の .panbar。site/design/c.html 360〜362 行。色は page.css の .pan が決める）。
// 送れる幅があるときだけ、Base UI が根に data-has-overflow-x を付け、棒を描く。言葉も、それを見て出す（page.css）
function ScrollArea({
  className,
  children,
  orientation = "vertical",
  label,
  hint,
  ...props
}: ScrollAreaPrimitive.Root.Props & {
  orientation?: "vertical" | "horizontal"
  label?: string
  hint?: React.ReactNode
}) {
  return (
    <ScrollAreaPrimitive.Root data-slot="scroll-area" className={cn("relative", className)} {...props}>
      <ScrollAreaPrimitive.Viewport
        data-slot="scroll-area-viewport"
        role={label ? "region" : undefined}
        aria-label={label}
        className="size-full outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-mint"
      >
        {children}
      </ScrollAreaPrimitive.Viewport>
      <ScrollBar orientation={orientation} />
      {hint ? (
        <span data-slot="scroll-area-hint" aria-hidden="true">
          {hint}
        </span>
      ) : null}
    </ScrollAreaPrimitive.Root>
  )
}

function ScrollBar({
  className,
  orientation = "vertical",
  ...props
}: ScrollAreaPrimitive.Scrollbar.Props) {
  // 横の棒は flex-col にする（shadcn/ui の元の作りのまま）。行の向きだと、つまみの flex-1 が横に伸びて、Base UI が決めたつまみの幅
  // （--scroll-area-thumb-width）を上書きする。2026-12-08 まで、つまみが溝いっぱいで、右の端まで送ると溝の外へはみ出した（hydshift.mjs が見る）
  return (
    <ScrollAreaPrimitive.Scrollbar
      data-slot="scroll-area-scrollbar"
      data-orientation={orientation}
      orientation={orientation}
      className={cn(
        "flex touch-none select-none data-horizontal:h-[3px] data-horizontal:flex-col data-horizontal:rounded-[2px] data-horizontal:bg-line2 data-vertical:w-[3px]",
        className
      )}
      {...props}
    >
      <ScrollAreaPrimitive.Thumb data-slot="scroll-area-thumb" className="relative flex-1 rounded-[2px] bg-teal" />
    </ScrollAreaPrimitive.Scrollbar>
  )
}

export { ScrollArea, ScrollBar }
