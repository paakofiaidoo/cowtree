import { useMemo, useState } from "react"
import { cn } from "cn"
import { ArrowDownIcon, ArrowUpIcon, ChevronsUpDownIcon } from "lucide-react"
import { Button } from "@/components/ui/button"
import { TableHead } from "@/components/ui/table"

export type SortColumn<T> = { id: string; name: string; value: (row: T) => string | number; down?: boolean; right?: boolean; className?: string }
type Sort = { id: string; down: boolean }

export function useSort<T>(rows: T[], columns: SortColumn<T>[], first: Sort) {
  const [sort, setSort] = useState(first)
  const list = useMemo(() => {
    const value = (columns.find((c) => c.id === sort.id) ?? columns[0]).value
    const turn = sort.down ? -1 : 1
    return rows.toSorted((a, b) => {
      const [x, y] = [value(a), value(b)]
      return x < y ? -turn : x > y ? turn : 0
    })
  }, [rows, columns, sort])
  const by = (c: SortColumn<T>) => setSort((s) => ({ id: c.id, down: s.id === c.id ? !s.down : !!c.down }))
  return { list, sort, by }
}

export function SortHead<T>({ column: c, sort, by }: { column: SortColumn<T>; sort: Sort; by: (c: SortColumn<T>) => void }) {
  const on = sort.id === c.id
  const Icon = !on ? ChevronsUpDownIcon : sort.down ? ArrowDownIcon : ArrowUpIcon
  return (
    <TableHead aria-sort={on ? (sort.down ? "descending" : "ascending") : "none"} className={cn(c.right && "text-right", c.className)}>
      <Button variant="ghost" size="sm" className={cn("-ml-2.5 text-muted-foreground", on && "text-foreground", c.right && "-mr-2.5 ml-0")} onClick={() => by(c)}>
        {c.name}
        <Icon data-icon="inline-end" />
      </Button>
    </TableHead>
  )
}
