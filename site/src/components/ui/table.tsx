import * as React from "react"
import { cn } from "cn"

// 表。shadcn/ui の Table から、行のホバーの地（押せない行が押せるように見える。DESIGN.md 2 章の 23 は、押せる物だけ）と、
// セルの折り返し禁止（狭い列で、名前がはみ出す）を外した。下絵 C（c.html 241 行）は行に地を付けていたが、同じ理由で付けない。
// 線は、表の上と、行の間だけ（外の枠は付けない）。色は C 案の罫線（--line。c.html 234 行）。列ごとの幅と字の大きさは、page.css が表ごとに決める
function Table({ className, ...props }: React.ComponentProps<"table">) {
  return (
    <table
      data-slot="table"
      className={cn("w-full border-collapse border-t border-line", className)}
      {...props}
    />
  )
}

function TableHeader({ className, ...props }: React.ComponentProps<"thead">) {
  return <thead data-slot="table-header" className={className} {...props} />
}

function TableBody({ className, ...props }: React.ComponentProps<"tbody">) {
  return <tbody data-slot="table-body" className={className} {...props} />
}

function TableRow({ className, ...props }: React.ComponentProps<"tr">) {
  return <tr data-slot="table-row" className={cn("border-b border-line", className)} {...props} />
}

function TableHead({ className, ...props }: React.ComponentProps<"th">) {
  return (
    <th
      data-slot="table-head"
      className={cn("py-[9px] pr-4 text-left align-baseline font-normal last:pr-0", className)}
      {...props}
    />
  )
}

function TableCell({ className, ...props }: React.ComponentProps<"td">) {
  return (
    <td
      data-slot="table-cell"
      className={cn("py-[9px] pr-4 text-left align-baseline last:pr-0", className)}
      {...props}
    />
  )
}

export { Table, TableHeader, TableBody, TableRow, TableHead, TableCell }
