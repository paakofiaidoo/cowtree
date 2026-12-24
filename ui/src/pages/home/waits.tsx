import { cn } from "cn"
import { useMemo, type FormEvent, type ReactNode } from "react"
import { GitPullRequestIcon } from "lucide-react"
import { AgentName, Face } from "@/components/face"
import { MockPreview } from "@/components/mock-preview"
import { SendNote } from "@/components/send-note"
import { Ago } from "@/components/time"
import { Button } from "@/components/ui/button"
import { Card, CardContent } from "@/components/ui/card"
import { InputGroup, InputGroupAddon, InputGroupButton, InputGroupInput } from "@/components/ui/input-group"
import { toast } from "@/components/ui/toast"
import { needs, type Need } from "@/data/agents"
import { act, live, useHub } from "@/data/hub"
import { pullName, pullsIn, queued } from "@/data/pulls"
import type { Pull } from "@/data/types"
import { useDraft, useSend } from "@/state/forms"
import { openChat, openMock, openPage, openPulls, view } from "@/state/view"

const MOST = 6
/** A long question is read in full before it is answered. */
const LONG = 220

/** All that cannot go on without the person, with the answer beside it. */
export function Waits() {
  const s = useHub((x) => x)
  const pulls = live.use((l) => l.pulls)
  const list = useMemo(() => needs(s), [s])
  const ready = useMemo(() => pullsIn(s, pulls, "ready").filter((p) => !queued(s, p)), [s, pulls])
  return (
    // Amber and a frame only while something waits; never taller than what it holds.
    <Card data-widget="Waits for you" className={cn("gap-0 self-start py-2 lg:col-span-8", list.length > 0 && "border-2 border-wait")}>
      <CardContent className="flex flex-col">
        <h2 className="sr-only">Waits for you</h2>
        {!list.length && <p className="py-4">Nothing waits for you. The agents go on by themselves.</p>}
        <ul className="flex flex-col">
          {list.slice(0, MOST).map((n) => (
            <NeedRow key={n.key} need={n} />
          ))}
        </ul>
        {list.length > MOST && (
          <Button variant="link" className="self-start px-0 py-3" onClick={() => openPage("you")}>
            See all {list.length}
          </Button>
        )}
        {ready.length > 0 && (
          <>
            <div className="flex items-center justify-between border-t pt-4 pb-1">
              <h3 className="font-bold">Ready to merge</h3>
              {ready.length > 3 && (
                <Button variant="link" size="sm" className="px-0" onClick={() => openPulls("ready")}>
                  See all {ready.length}
                </Button>
              )}
            </div>
            <ul className="flex flex-col">
              {ready.slice(0, 3).map((p) => (
                <ReadyRow key={p.url} p={p} />
              ))}
            </ul>
          </>
        )}
      </CardContent>
    </Card>
  )
}

function NeedRow({ need: n }: { need: Need }) {
  const long = n.text.length > LONG
  return (
    <li data-need={n.key} className="flex gap-4 border-b py-5 last:border-0">
      <Face name={n.agent} size="lg" className="max-sm:hidden" />
      <div className="flex min-w-0 flex-1 flex-col gap-3">
        <div className="flex flex-col gap-1">
          <p className="text-sm text-muted-foreground">
            <AgentName name={n.agent} className="font-semibold text-foreground" />, {n.label.toLowerCase()}, <Ago at={n.at} />
          </p>
          <p className="line-clamp-4 text-lg leading-snug font-semibold wrap-anywhere">{n.text}</p>
        </div>
        {long ? (
          <Line>
            <Button onClick={() => openChat(n.agent, "you")}>Read all and answer</Button>
          </Line>
        ) : n.kind === "yes" ? (
          <YesNo need={n} />
        ) : n.kind === "ask" ? (
          <Answer need={n} options={n.options} />
        ) : (
          <Look need={n} />
        )}
      </div>
      {n.kind === "mock" && <MockPreview mock={n.mock} className="w-40 shrink-0 self-start max-sm:hidden" />}
    </li>
  )
}

const Line = ({ children }: { children: ReactNode }) => <div className="flex flex-wrap items-center gap-2">{children}</div>

function useAnswer(need: Need) {
  const form = useSend(need.key)
  const go = async (run: () => Promise<unknown>, done: string, clear: string[] = []) => {
    if (await form.send(run, "", clear)) toast.add({ title: done, type: "success" })
  }
  return { ...form, go }
}

function YesNo({ need }: { need: Need }) {
  const { note, sending, go } = useAnswer(need)
  const decide = (yes: boolean) => void go(() => act("decide", { id: need.id, yes, text: "" }), yes ? "You said yes." : "You said no.")
  return (
    <>
      <Line>
        <Button disabled={sending} onClick={() => decide(true)}>
          Yes, do it
        </Button>
        <Button variant="outline" disabled={sending} onClick={() => decide(false)}>
          No, do not
        </Button>
        <Button variant="ghost" className="text-muted-foreground" onClick={() => openChat(need.agent, "you")}>
          Answer with a note
        </Button>
      </Line>
      <SendNote note={note} />
    </>
  )
}

function Answer({ need, options }: { need: Need; options: string[] }) {
  const box = need.key + "-text"
  const [text, setText] = useDraft(box, "")
  const { note, sending, say, go } = useAnswer(need)
  const answer = (t: string) => void go(() => act("answer", { id: need.id, text: t }), "Your answer is sent.", [box])
  function submit(e: FormEvent) {
    e.preventDefault()
    if (text.trim()) return answer(text.trim())
    say({ ok: false, text: "Write your answer first." })
    document.getElementById(box)?.focus()
  }
  return (
    <>
      {options.length > 0 && (
        <Line>
          {options.map((o) => (
            <Button key={o} variant="outline" disabled={sending} onClick={() => answer(o)}>
              {o}
            </Button>
          ))}
        </Line>
      )}
      <form noValidate onSubmit={submit} className="max-w-lg">
        <InputGroup>
          <InputGroupInput
            id={box}
            maxLength={2000}
            autoComplete="off"
            aria-label="Your answer"
            aria-invalid={note?.ok === false && !text.trim()}
            placeholder={options.length ? "Or write your own answer" : "Write your answer"}
            value={text}
            onChange={(e) => setText(e.target.value)}
          />
          <InputGroupAddon align="inline-end">
            <InputGroupButton type="submit" variant="default" size="sm" className="h-7 rounded-md px-3" disabled={sending}>
              Send
            </InputGroupButton>
          </InputGroupAddon>
        </InputGroup>
      </form>
      <SendNote note={note} />
    </>
  )
}

function Look({ need }: { need: Need }) {
  const { note, sending, go } = useAnswer(need)
  return (
    <>
      <Line>
        <Button onClick={() => openMock(need.id)}>Look at it</Button>
        <Button variant="outline" disabled={sending} onClick={() => void go(() => act("mock", { id: need.id, what: "approve", text: "" }), "The mock is approved.")}>
          Approve
        </Button>
      </Line>
      <SendNote note={note} />
    </>
  )
}

function ReadyRow({ p }: { p: Pull }) {
  return (
    <li className="flex items-center gap-3 border-b py-3 last:border-0">
      <GitPullRequestIcon aria-hidden="true" className="size-5 shrink-0 text-done max-sm:hidden" />
      <div className="min-w-0 flex-1">
        <a href={p.url} target="_blank" rel="noopener noreferrer" className="line-clamp-2 font-semibold underline-offset-3 hover:underline">
          {p.title}
        </a>
        <p className="text-sm text-muted-foreground">{pullName(p)}</p>
      </div>
      <Button variant="outline" size="sm" onClick={() => view.set({ pullAsk: { what: "merge", pull: p } })}>
        Merge
      </Button>
    </li>
  )
}
