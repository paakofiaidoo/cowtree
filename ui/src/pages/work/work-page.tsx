import { useMemo } from "react"
import { SearchIcon, XIcon } from "lucide-react"
import { cn } from "cn"
import { Face } from "@/components/face"
import { SendNote } from "@/components/send-note"
import { Button } from "@/components/ui/button"
import { InputGroup, InputGroupAddon, InputGroupInput } from "@/components/ui/input-group"
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select"
import { DropdownMenu, DropdownMenuContent, DropdownMenuGroup, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu"
import { Toggle } from "@/components/ui/toggle"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip"
import { useHub } from "@/data/hub"
import { nameOf, needs, people } from "@/data/agents"
import type { HubState } from "@/data/types"
import { allWork } from "@/lib/text"
import { useSend } from "@/state/forms"
import { view } from "@/state/view"
import { ActiveCount } from "@/components/active-count"
import { Board } from "./board"
import { Orders } from "./orders"
import { NeedsOwner } from "./needs-owner"

export function WorkPage() {
  const { note } = useSend("move")
  const orders = view.use((v) => v.orders)
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <header className="flex shrink-0 flex-col gap-3 px-4 pt-5 pb-4 md:px-8 md:pt-7">
        <div className="flex flex-wrap items-end justify-between gap-x-8 gap-y-3">
          <div>
            <h1 className="text-2xl font-bold tracking-tight">Work</h1>
            <p className="pt-0.5 text-sm text-muted-foreground">Drag a card, or click it to see more. In Done means: you accept the work.</p>
          </div>
          <div className="flex w-full min-w-0 flex-col gap-3 md:w-auto md:items-end">
            <ActiveCount />
            <Filters />
          </div>
        </div>
        <SendNote note={note} />
      </header>
      <NeedsOwner />
      {orders ? <Orders /> : <Board />}
    </div>
  )
}

const productsOf = (s: HubState) => [...new Set(allWork(s).map((t) => t.product))].filter(Boolean).sort()

/** Faces in the row; the others are behind the +n button. */
const FACES = 8

function Filters() {
  const s = useHub((x) => x)
  const { agent, product, words } = { agent: view.use((v) => v.byAgent), product: view.use((v) => v.byProduct), words: view.use((v) => v.words) }
  const holders = useMemo(() => people(s).filter((a) => allWork(s).some((t) => t.agent === a.name) || needs(s, a.name).length), [s])
  const products = useMemo(() => productsOf(s), [s])
  const orders = view.use((v) => v.orders)
  const { shown, rest } = useMemo(() => {
    const first = holders.slice(0, FACES)
    const chosen = holders.find((a) => a.name === agent)
    if (chosen && !first.includes(chosen)) first[first.length - 1] = chosen
    return { shown: first, rest: holders.filter((a) => !first.includes(a)) }
  }, [holders, agent])
  const some = agent || product || words || orders
  return (
    <div className="flex w-full min-w-0 flex-wrap items-center gap-3 md:w-auto">
      <InputGroup className="w-full bg-card sm:w-52">
        <InputGroupAddon>
          <SearchIcon />
        </InputGroupAddon>
        <InputGroupInput type="search" placeholder="Find a card" aria-label="Find a card" value={words} onChange={(e) => view.set({ words: e.target.value })} />
      </InputGroup>
      <ToggleGroup
        aria-label="Cards of one agent"
        value={agent ? [agent] : []}
        onValueChange={(v) => view.set({ byAgent: (v[0] as string) ?? "" })}
        spacing={0}
        className="max-w-full overflow-x-auto p-1 no-scrollbar"
      >
        {shown.map((a) => (
          <Tooltip key={a.name}>
            <TooltipTrigger
              render={
                <ToggleGroupItem
                  value={a.name}
                  aria-label={nameOf(s, a.name)}
                  className={cn("-ml-1.5 h-auto min-w-0 rounded-full! p-0! first:ml-0 hover:z-10 hover:bg-transparent aria-pressed:z-10 aria-pressed:bg-transparent aria-pressed:ring-3 aria-pressed:ring-ring")}
                />
              }
            >
              <Face name={a.name} className="ring-2 ring-background" />
            </TooltipTrigger>
            <TooltipContent>{nameOf(s, a.name)}</TooltipContent>
          </Tooltip>
        ))}
      </ToggleGroup>
      {rest.length > 0 && (
        <DropdownMenu>
          <DropdownMenuTrigger render={<Button variant="secondary" size="sm" className="-ml-2 rounded-full" aria-label={`${rest.length} more agents`} />}>+{rest.length}</DropdownMenuTrigger>
          <DropdownMenuContent className="max-h-80 w-56">
            <DropdownMenuGroup>
              {rest.map((a) => (
                <DropdownMenuItem key={a.name} onClick={() => view.set({ byAgent: a.name })}>
                  <Face name={a.name} size="sm" />
                  {nameOf(s, a.name)}
                </DropdownMenuItem>
              ))}
            </DropdownMenuGroup>
          </DropdownMenuContent>
        </DropdownMenu>
      )}
      {products.length > 0 && (
        <Select value={product || "all"} onValueChange={(v) => view.set({ byProduct: v === "all" ? "" : (v as string) })}>
          <SelectTrigger aria-label="Product" className="min-w-36 bg-card">
            <SelectValue>{product || "All products"}</SelectValue>
          </SelectTrigger>
          <SelectContent alignItemWithTrigger={false}>
            <SelectGroup>
              <SelectItem value="all">All products</SelectItem>
              {products.map((p) => (
                <SelectItem key={p} value={p}>
                  {p}
                </SelectItem>
              ))}
            </SelectGroup>
          </SelectContent>
        </Select>
      )}
      <Toggle variant="outline" className="bg-card" pressed={orders} onPressedChange={(on) => view.set({ orders: on })}>
        Orders
      </Toggle>
      {some && (
        <Button variant="ghost" onClick={() => view.set({ byAgent: "", byProduct: "", words: "", orders: false })}>
          <XIcon data-icon="inline-start" />
          Clear
        </Button>
      )}
    </div>
  )
}
