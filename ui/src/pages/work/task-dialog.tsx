import type { ReactNode } from "react"
import { AgentName, Face } from "@/components/face"
import { ProductTag } from "@/components/product-tag"
import { RichText } from "@/components/rich-text"
import { SendNote } from "@/components/send-note"
import { StageIcon } from "@/components/stage-icon"
import { Ago } from "@/components/time"
import { Button } from "@/components/ui/button"
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { Progress } from "@/components/ui/progress"
import { Select, SelectContent, SelectGroup, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select"
import { Textarea } from "@/components/ui/textarea"
import { act, useHub } from "@/data/hub"
import { moveTask } from "@/data/board"
import { agentOf, nameOf } from "@/data/agents"
import type { Stage, Task } from "@/data/types"
import { allWork, keyOf, linkName, linkOf, titleOf } from "@/lib/text"
import { useDraft, useSend } from "@/state/forms"
import { openChat, view } from "@/state/view"
import { flash } from "./flash"

const shut = () => view.set({ task: 0 })

export function TaskDialog() {
  const id = view.use((v) => v.task)
  const task = useHub((s) => (id ? allWork(s).find((t) => t.id === id) : undefined))
  return (
    <Dialog open={!!task} onOpenChange={(open) => !open && shut()}>
      {task && <Body task={task} />}
    </Dialog>
  )
}

const Fact = ({ name, children }: { name: string; children: ReactNode }) => (
  <div className="flex min-w-0 flex-col gap-1">
    <dt className="text-xs text-muted-foreground">{name}</dt>
    <dd className="flex min-w-0 items-center gap-2 text-sm font-medium">{children}</dd>
  </div>
)

function Body({ task: t }: { task: Task }) {
  const stages = useHub((s) => s.stages)
  const holder = useHub((s) => (t.agent && agentOf(s, t.agent)?.status === "active" ? nameOf(s, t.agent) : ""))
  const { send } = useSend("move")
  const link = linkOf(t)
  const title = titleOf(t)
  const percent = Number(t.percent) || 0
  function move(stage: Stage) {
    if (stage === t.stage) return
    shut()
    flash.set({ task: t.id })
    void send(() => moveTask(t.id, stage, null))
  }
  return (
    <DialogContent className="grid max-h-[88dvh] gap-0 overflow-y-auto p-0 scrollbar-thin sm:max-w-3xl md:grid-cols-[1fr_16rem]">
      <div className="flex min-w-0 flex-col gap-5 p-5 md:p-7">
        <DialogHeader className="pr-8 md:pr-0">
          <DialogDescription>{keyOf(t)}</DialogDescription>
          <DialogTitle className="text-xl font-bold wrap-anywhere">{title}</DialogTitle>
        </DialogHeader>
        {t.text !== title && <RichText text={t.text} className="text-base" />}
        <section className="flex flex-col gap-3">
          <h3 className="font-bold">Comments and notes</h3>
          <Comment id={t.id} holder={holder} />
          {t.log.length > 0 && (
            <ol className="flex flex-col gap-3">
              {t.log.toReversed().map((l, i) => (
                <li key={t.log.length - i} className="flex gap-3">
                  <Face name={l.actor} />
                  <div className="min-w-0 flex-1">
                    <p className="text-xs text-muted-foreground">
                      <AgentName name={l.actor} className="text-sm font-semibold text-foreground" /> {l.what}, <Ago at={l.at} />
                    </p>
                    <RichText text={l.text} className="text-sm" />
                  </div>
                </li>
              ))}
            </ol>
          )}
        </section>
      </div>
      <div className="flex min-w-0 flex-col gap-5 border-t bg-muted/60 p-5 md:border-t-0 md:border-l md:pt-14">
        <div className="flex flex-col gap-1.5">
          <label htmlFor="mv" className="text-xs text-muted-foreground">
            Move to
          </label>
          <Select value={t.stage} onValueChange={(v) => move(v as Stage)}>
            <SelectTrigger id="mv" className="w-full bg-card">
              <SelectValue>
                <StageIcon stage={t.stage} />
                {stages.find(([id]) => id === t.stage)?.[1]}
              </SelectValue>
            </SelectTrigger>
            <SelectContent alignItemWithTrigger={false}>
              <SelectGroup>
                {stages.map(([id, name]) => (
                  <SelectItem key={id} value={id}>
                    <StageIcon stage={id} />
                    {name}
                  </SelectItem>
                ))}
              </SelectGroup>
            </SelectContent>
          </Select>
        </div>
        <dl className="flex flex-col gap-4">
          <Fact name="Agent">
            <Face name={t.agent} size="sm" />
            <AgentName name={t.agent} />
          </Fact>
          <Fact name="From">
            <AgentName name={t.giver} />
            <Ago at={t.at} className="font-normal text-muted-foreground" />
          </Fact>
          {t.product && (
            <Fact name="Product">
              <ProductTag name={t.product} />
            </Fact>
          )}
          {link && (
            <Fact name="Link">
              <a href={link} target="_blank" rel="noopener noreferrer" className="truncate underline underline-offset-3">
                {linkName(link)}
              </a>
            </Fact>
          )}
          {percent > 0 && (
            <Fact name="Progress">
              <Progress value={percent} aria-label={`${percent}% done`} className="flex-1" />
              {percent}%
            </Fact>
          )}
        </dl>
        {holder && (
          <Button className="mt-auto" onClick={() => openChat(t.agent)}>
            Chat with {holder}
          </Button>
        )}
      </div>
    </DialogContent>
  )
}

function Comment({ id, holder }: { id: number; holder: string }) {
  const key = "comment:" + id
  const [text, setText] = useDraft(key, "")
  const { note, sending, say, send } = useSend(key)
  function go() {
    if (!text.trim()) return say({ ok: false, text: "Write the comment first." })
    void send(() => act("comment", { id, text }), holder ? `Saved. ${holder} gets it.` : "Saved. The agent that takes this work reads it.", [key])
  }
  return (
    <form
      className="flex flex-col gap-2"
      onSubmit={(e) => {
        e.preventDefault()
        go()
      }}
    >
      <Textarea aria-label="Your comment" placeholder="Write a comment" value={text} rows={2} maxLength={4000} aria-invalid={note && !note.ok ? true : undefined} onChange={(e) => setText(e.target.value)} />
      <div className="flex items-center justify-between gap-3">
        <SendNote note={note} />
        <Button type="submit" size="sm" className="ml-auto" disabled={sending}>
          Comment
        </Button>
      </div>
    </form>
  )
}
