import { unsent, useKeptAnswer } from "@/components/mock-drafts"
import { memo, type ReactNode } from "react"
import { AgentName, Face } from "@/components/face"
import { settle } from "@/components/mock-live"
import { DisapproveButton, MockDecide } from "@/components/mock-decide"
import { MockPreview } from "@/components/mock-preview"
import { SendNote } from "@/components/send-note"
import { RichText } from "@/components/rich-text"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Message, MessageAvatar, MessageContent } from "@/components/ui/message"
import { Textarea } from "@/components/ui/textarea"
import { act, useHub } from "@/data/hub"
import { nameOf, type Need } from "@/data/agents"
import { useDraft, useSend } from "@/state/forms"
import { openMock } from "@/state/view"

/** Something an agent cannot go on without: a yes, an answer, or a look at a mock. */
export const NeedCard = memo(function NeedCard({ need }: { need: Need }) {
  return (
    <Message className="pt-4 pb-1">
      <MessageAvatar className="w-9 self-start bg-transparent">
        <Face name={need.agent} />
      </MessageAvatar>
      <MessageContent>
        <Card data-need={need.key} className="w-full max-w-[min(38rem,100%)] border-2 border-wait">
          <CardHeader>
            <CardDescription>
              From <AgentName name={need.agent} />
              {need.kind === "ask" && <span className="tabular-nums"> #{need.id}</span>}
            </CardDescription>
            <CardTitle className="pt-1 text-lg font-bold">
              <RichText text={need.text} />
            </CardTitle>
            <CardAction>
              <Badge variant="wait">{need.label}</Badge>
            </CardAction>
          </CardHeader>
          <CardContent className="flex flex-col gap-4">
            {need.kind === "yes" && <YesNo need={need} />}
            {need.kind === "ask" && <Answer need={need} options={need.options} />}
            {need.kind === "mock" && (
              <>
                <MockPreview mock={need.mock} />
                <MockAnswer need={need} />
              </>
            )}
          </CardContent>
        </Card>
      </MessageContent>
    </Message>
  )
})

function TextField({ id, label, value, onChange, bad, most = 2000 }: { id: string; label: string; value: string; onChange: (v: string) => void; bad?: boolean; most?: number }) {
  return (
    <Field data-invalid={bad || undefined}>
      <FieldLabel htmlFor={id}>{label}</FieldLabel>
      <Textarea id={id} maxLength={most} value={value} aria-invalid={bad || undefined} onChange={(e) => onChange(e.target.value)} />
      {most - value.length < 500 && <FieldDescription>{most - value.length} characters left</FieldDescription>}
    </Field>
  )
}
const Buttons = ({ children }: { children: ReactNode }) => <div className="flex flex-wrap gap-2">{children}</div>

function useAnswer(need: Need) {
  const box = need.key + "-text"
  const [text, setText] = useDraft(box, "")
  const form = useSend(need.key)
  const written = (what: string) => {
    if (text.trim()) return true
    form.say({ ok: false, text: what })
    document.getElementById(box)?.focus()
    return false
  }
  return { ...form, box, text, setText, written, bad: form.note?.ok === false && !text.trim() }
}

function YesNo({ need }: { need: Need }) {
  const { box, text, setText, note, sending, send } = useAnswer(need)
  const decide = (yes: boolean) => void send(() => act("decide", { id: need.id, yes, text: text.trim() }), yes ? "You said yes." : "You said no.", [box])
  return (
    <>
      <TextField id={box} label="Add a note (not required)" value={text} onChange={setText} />
      <Buttons>
        <Button disabled={sending} onClick={() => decide(true)}>
          Yes, do it
        </Button>
        <Button variant="outline" disabled={sending} onClick={() => decide(false)}>
          No, do not
        </Button>
      </Buttons>
      <SendNote note={note} />
    </>
  )
}

function Answer({ need, options }: { need: Need; options: string[] }) {
  const { box, text, setText, note, sending, send, written, bad } = useAnswer(need)
  const answer = (t: string) => void send(() => act("answer", { id: need.id, text: t }), "Sent.", [box])
  return (
    <>
      {options.length > 0 && (
        <Buttons>
          {options.map((o) => (
            <Button key={o} variant="outline" disabled={sending} onClick={() => answer(o)}>
              {o}
            </Button>
          ))}
        </Buttons>
      )}
      <TextField id={box} label={options.length ? "Or write your own answer" : "Your answer"} value={text} onChange={setText} bad={bad} />
      <Buttons>
        <Button data-send disabled={sending} onClick={() => written("Write your answer first.") && answer(text.trim())}>
          Send answer
        </Button>
      </Buttons>
      <SendNote note={note} />
    </>
  )
}

export function MockAnswer({ need, stale }: { need: Need; stale?: boolean }) {
  const { box, text, setText, note, sending, send, written, bad } = useAnswer(need)
  const who = useHub((s) => nameOf(s, need.agent))
  useKeptAnswer(need.kind === "mock" ? need.mock : undefined)
  const notes = need.kind === "mock" && unsent(need.mock) > 0
  const say = (what: "approve" | "changes" | "comment", ok: string) => void send(() => settle().then(() => act("mock", { id: need.id, what, text: text.trim() })), ok, [box])
  if (need.kind === "mock" && need.mock.gone) return <MockDecide mock={need.mock} />
  return (
    <>
      <TextField id={box} label="What must change, or a comment" most={20000} value={text} onChange={setText} bad={bad} />
      <Buttons>
        <Button disabled={sending || stale} onClick={() => say("approve", "")}>
          Approve
        </Button>
        {need.kind === "mock" && <DisapproveButton mock={need.mock} />}
        <Button variant="outline" disabled={sending} onClick={() => (notes || written("Write what must change first.")) && say("changes", "")}>
          Ask for changes
        </Button>
        <Button variant="outline" disabled={sending} onClick={() => (notes || written("Write the comment first.")) && say("comment", `Sent to ${who}. It is in your chat.`)}>
          Only comment
        </Button>
        <Button variant="ghost" onClick={() => openMock(need.id)}>
          Open big
        </Button>
      </Buttons>
      <SendNote note={note} />
    </>
  )
}
