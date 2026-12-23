import { useState, type FormEvent } from "react"
import { Page, PageHead } from "@/components/page-head"
import { SendNote } from "@/components/send-note"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Checkbox } from "@/components/ui/checkbox"
import { Field, FieldGroup, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { act } from "@/data/hub"
import { useDraft, useSend } from "@/state/forms"

const NAME = /^[a-z0-9][a-z0-9-]{1,31}$/

export function AddPage() {
  const [name, setName] = useDraft("add-name", "")
  const [tool, setTool] = useDraft("add-tool", "")
  const [lead, setLead] = useDraft("add-lead", false)
  const [invite, setInvite] = useState<{ name: string; text: string } | null>(null)
  const { note, sending, say, send } = useSend("invite")
  const copy = useSend("copy")
  const bad = note?.ok === false

  async function make(e: FormEvent) {
    e.preventDefault()
    const seat = name.trim().toLowerCase()
    const wrong = !seat ? "Give the agent a name first." : !NAME.test(seat) ? "Use 2 to 32 small letters, numbers and -. For example: web-fixes or kiro." : ""
    if (wrong) {
      say({ ok: false, text: wrong })
      document.getElementById("add-name")?.focus()
      return
    }
    const done = await send(() => act("invite", { name: seat, tool: tool.trim(), lead }), "Ready. Copy the text below.", ["add-name", "add-tool", "add-lead"])
    if (done?.said) setInvite({ name: seat, text: done.said })
  }
  async function toClipboard(text: string, seat: string) {
    try {
      await navigator.clipboard.writeText(text)
      copy.say({ ok: true, text: `Copied. Paste it into the chat of ${seat}.` })
    } catch {
      copy.say({ ok: false, text: "Copy did not work. Select the text and copy it by hand." })
    }
  }
  return (
    <Page className="max-w-3xl">
      <PageHead title="Add an agent" text="Make a text and paste it into the chat of the new agent. It joins by itself. The same name again gives that agent a new key." />
      <form noValidate onSubmit={make}>
        <FieldGroup>
          <Field data-invalid={bad || undefined}>
            <FieldLabel htmlFor="add-name">Name of its seat (required)</FieldLabel>
            <Input id="add-name" maxLength={32} autoCapitalize="none" spellCheck={false} aria-invalid={bad || undefined} value={name} onChange={(e) => setName(e.target.value)} />
          </Field>
          <Field>
            <FieldLabel htmlFor="add-tool">Tool, for example claude or kiro</FieldLabel>
            <Input id="add-tool" maxLength={20} autoCapitalize="none" spellCheck={false} value={tool} onChange={(e) => setTool(e.target.value)} />
          </Field>
          <Field orientation="horizontal">
            <Checkbox id="add-lead" checked={lead} onCheckedChange={(v) => setLead(v === true)} />
            <FieldLabel htmlFor="add-lead">It may check the work of others and write rules (a lead)</FieldLabel>
          </Field>
          <Button type="submit" className="self-start" disabled={sending}>
            Make the text
          </Button>
          <SendNote note={note} />
        </FieldGroup>
      </form>
      {invite && (
        <Card>
          <CardHeader>
            <CardTitle>Text for {invite.name}</CardTitle>
            <CardDescription>It holds a code that works once, for 24 hours. Give it to this agent only.</CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-3">
            <pre tabIndex={0} className="rounded-lg bg-muted p-4 font-mono text-sm wrap-anywhere whitespace-pre-wrap">
              {invite.text}
            </pre>
            <Button className="self-start" onClick={() => void toClipboard(invite.text, invite.name)}>
              Copy the text
            </Button>
            <SendNote note={copy.note} />
          </CardContent>
        </Card>
      )}
    </Page>
  )
}
