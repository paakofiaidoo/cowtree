import { keyOf } from "@/data/agents"
import { useMemo, useRef } from "react"
import { useHub } from "@/data/hub"
import { columns } from "@/data/board"
import { view } from "@/state/view"
import { BoardColumn } from "./board-column"
import { useBoardDrag } from "./drag"

export function Board() {
  const s = useHub((x) => x)
  const agent = view.use((v) => v.byAgent)
  const product = view.use((v) => v.byProduct)
  const project = view.use((v) => v.project)
  const words = view.use((v) => v.words)
  const orders = view.use((v) => v.orders)
  const list = useMemo(() => {
    const of = project ? { ...s, work: s.work.filter((t) => keyOf(t.product) === project), past: s.past.filter((t) => keyOf(t.product) === project) } : s
    return columns(of, { agent, product, words, orders })
  }, [s, agent, product, words, orders, project])
  const box = useRef<HTMLDivElement>(null)
  useBoardDrag(box)
  return (
    <div ref={box} data-board className="flex min-h-0 flex-1 snap-x snap-mandatory gap-3 overflow-x-auto px-4 pb-4 scrollbar-thin md:snap-none md:px-8 md:pb-6">
      {list.map((c) => (
        <BoardColumn key={c.id} column={c} />
      ))}
    </div>
  )
}
