import { Button as ButtonPrimitive } from "@base-ui/react/button"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "cn"

// ボタン。shadcn/ui の Button を、下絵 C のボタン 3 種（site/design/c.html）に替えた。
//   default   … 入手のボタン（87〜89 行）。--teal の地に、ページの地の色の字。押すと 1px 沈む
//   outline   … 「試す」のボタン（106〜107 行）。--teal の縁に --mint の字。ホバーで --teal の地（「試す」のボタンは、page.css の .try で
//               ホバーを --chip の地に替え、押したボタンを --teal で塗る）
//   secondary … 「初めの画面に戻す」（177〜178 行）。--line2 の縁。ホバーで --chip の地
// 光らせない（光彩・ぼかした影・動く縁取りを付けない。DESIGN.md 3 章）。フォーカスは、ページのほかの部品と同じ 2px の線。
// 変化は地と字の色だけで、0.12 秒（DESIGN.md 2.4 の 24）。リンクのボタンは <a> に buttonVariants() を付けて作る
const buttonVariants = cva(
  "inline-flex shrink-0 cursor-pointer items-center justify-center font-sans no-underline whitespace-nowrap transition-colors duration-[120ms] select-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-mint motion-reduce:transition-none",
  {
    variants: {
      variant: {
        default: "rounded-[5px] bg-teal text-background hover:bg-teal-h hover:text-background active:translate-y-px",
        outline: "rounded-sm border border-teal bg-transparent text-mint hover:bg-teal hover:text-background",
        secondary: "rounded-sm border border-line2 bg-transparent text-strong hover:bg-chip",
      },
      size: {
        default: "h-12 px-4 text-base leading-none font-bold",
        sm: "px-3 pt-[5px] pb-[6px] text-sm leading-[1.3] font-medium",
        xs: "px-[11px] pt-[3px] pb-[4px] text-[13px] leading-[1.4] font-medium",
      },
    },
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  }
)

function Button({
  className,
  variant = "default",
  size = "default",
  ...props
}: ButtonPrimitive.Props & VariantProps<typeof buttonVariants>) {
  return (
    <ButtonPrimitive
      data-slot="button"
      className={cn(buttonVariants({ variant, size, className }))}
      {...props}
    />
  )
}

export { Button, buttonVariants }
