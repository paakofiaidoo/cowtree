import { Button } from "@/components/ui/button"
import { Item, ItemContent, ItemDescription, ItemGroup, ItemTitle } from "@/components/ui/item"
import { Ago } from "@/components/time"
import { isOrder } from "@/data/board"
import { useHub } from "@/data/hub"
import { allWork, titleOf } from "@/lib/text"
import { view } from "@/state/view"

/** The orders that are still open, each with the tasks made from it. */
export function Orders() {
  const s = useHub((x) => x)
  const all = allWork(s)
  const orders = s.work.filter(isOrder).toSorted((a, b) => b.id - a.id)
  return (
    <ItemGroup className="min-h-0 flex-1 overflow-y-auto px-4 pb-6 md:px-8">
      {!orders.length && <p className="text-sm text-muted-foreground">No open order.</p>}
      {orders.map((o) => {
        const made = all.filter((t) => t.source === String(o.id))
        return (
          <Item key={o.id} variant="outline" className="bg-card">
            <ItemContent>
              <ItemTitle>
                <Button variant="ghost" size="row" onClick={() => view.set({ task: o.id })}>
                  {titleOf(o)}
                </Button>
              </ItemTitle>
              <ItemDescription>
                Order {o.id} · <Ago at={o.at} />
              </ItemDescription>
              <div className="flex flex-wrap gap-2">
                {made.map((t) => (
                  <Button key={t.id} variant="secondary" size="xs" onClick={() => view.set({ task: t.id })}>
                    <span data-stage={t.stage} className="size-2 rounded-full bg-stage" />
                    Task {t.id}
                  </Button>
                ))}
                {!made.length && <span className="text-sm text-muted-foreground">No task made from it yet</span>}
              </div>
            </ItemContent>
          </Item>
        )
      })}
    </ItemGroup>
  )
}
