import { useMemo, useState, type FormEvent } from "react"
import { ArrowLeftIcon, SendHorizontalIcon } from "lucide-react"
import { Face } from "@/components/face"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardFooter, CardHeader, CardTitle } from "@/components/ui/card"
import { InputGroup, InputGroupAddon, InputGroupButton, InputGroupInput } from "@/components/ui/input-group"
import { toast } from "@/components/ui/toast"
import { nameOf } from "@/data/agents"
import { act, useHub } from "@/data/hub"
import type { HubState, Message } from "@/data/types"
import { view } from "@/state/view"

type Pair = { key: string; a: string; b: string; last: Message[] }

/** Messages between two seats, newest pair first. */
function pairsOf(s: HubState): Pair[] {
  const seats = new Set(s.agents.map((x) => x.name))
  const pairs = new Map<string, Pair>()
  for (const m of s.messages) {
    if (!seats.has(m.sender) || !seats.has(m.recipient)) continue
    const [a, b] = [m.sender, m.recipient].sort()
    const key = a + " " + b
    const pair = pairs.get(key) ?? { key, a, b, last: [] }
    pair.last = [...pair.last.slice(-4), m]
    pairs.set(key, pair)
  }
  return [...pairs.values()].sort((x, y) => y.last.at(-1)!.id - x.last.at(-1)!.id)
}

export function AllChats() {
  const s = useHub((x) => x)
  const pairs = useMemo(() => pairsOf(s), [s])
  return (
    <section aria-label="All chats" className="flex min-h-0 min-w-0 flex-1 flex-col bg-room">
      <header className="flex h-16 shrink-0 items-center gap-3 border-b bg-card px-3 md:px-6">
        <Button variant="ghost" size="icon-lg" className="-ml-1 md:hidden" aria-label="Back to the chats" onClick={() => view.set({ show: "list" })}>
          <ArrowLeftIcon />
        </Button>
        <h2 className="font-bold">All chats between seats</h2>
      </header>
      <div className="grid min-h-0 flex-1 content-start gap-3 overflow-y-auto p-3 scrollbar-thin md:p-6 lg:grid-cols-2">
        {pairs.map((p) => (
          <Chat key={p.key} pair={p} />
        ))}
        {!pairs.length && <p className="text-sm text-muted-foreground">No seat wrote to another yet.</p>}
      </div>
    </section>
  )
}

function Chat({ pair }: { pair: Pair }) {
  const s = useHub((x) => x)
  const [text, setText] = useState("")
  const [sending, setSending] = useState(false)
  const names = `${nameOf(s, pair.a)} and ${nameOf(s, pair.b)}`
  async function go(e: FormEvent) {
    e.preventDefault()
    if (!text.trim() || sending) return
    setSending(true)
    try {
      for (const to of [pair.a, pair.b]) await act("say", { to, text: `To ${names}: ${text.trim()}` })
      setText("")
    } catch (err) {
      toast.add({ title: err instanceof Error ? err.message : "The hub does not answer.", type: "error" })
    }
    setSending(false)
  }
  return (
    <Card size="sm" data-pair={pair.key}>
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          <Face name={pair.a} size="sm" />
          <Face name={pair.b} size="sm" />
          {names}
        </CardTitle>
      </CardHeader>
      <CardContent className="flex flex-col gap-2 text-sm">
        {pair.last.map((m) => (
          <p key={m.id} className="rounded-lg bg-muted px-3 py-2 wrap-anywhere">
            <b>{nameOf(s, m.sender)}</b> {m.text}
          </p>
        ))}
      </CardContent>
      <CardFooter>
        <form onSubmit={go} className="w-full">
          <InputGroup>
            <InputGroupInput aria-label={`Write to ${names}`} placeholder="Chime in" maxLength={1900} value={text} onChange={(e) => setText(e.target.value)} />
            <InputGroupAddon align="inline-end">
              <InputGroupButton type="submit" size="icon-xs" aria-label="Send" disabled={sending || !text.trim()}>
                <SendHorizontalIcon />
              </InputGroupButton>
            </InputGroupAddon>
          </InputGroup>
        </form>
      </CardFooter>
    </Card>
  )
}
