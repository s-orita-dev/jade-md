"use client"

import { Toggle as TogglePrimitive } from "@base-ui/react/toggle"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "cn"

// 押すと押したままになるボタン。shadcn/ui の Toggle の見た目を空にした（「試す」のボタンの見た目は、Button の outline と、
// page.css の .try が決める。押したボタンは地を塗る）。角・影・光は付けない（DESIGN.md 3 章）。
// フォーカスは、ページのほかの部品と同じ 2px の線（shadcn/ui の既定の 3px の輪は、ぼかした影に見えるので使わない）
const toggleVariants = cva(
  "group/toggle cursor-pointer bg-transparent text-left transition-colors duration-[120ms] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus disabled:pointer-events-none disabled:opacity-50 motion-reduce:transition-none",
  {
    variants: {
      variant: {
        default: "",
      },
      size: {
        default: "",
      },
    },
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  }
)

function Toggle({
  className,
  variant = "default",
  size = "default",
  ...props
}: TogglePrimitive.Props & VariantProps<typeof toggleVariants>) {
  return (
    <TogglePrimitive
      data-slot="toggle"
      className={cn(toggleVariants({ variant, size, className }))}
      {...props}
    />
  )
}

export { Toggle, toggleVariants }
