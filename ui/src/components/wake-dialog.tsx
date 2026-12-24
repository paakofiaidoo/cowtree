import { useEffect, useState, type FormEvent } from "react"
import { SendNote } from "@/components/send-note"
import { Ago } from "@/components/time"
import { Button } from "@/components/ui/button"
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { Field, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { nameOf } from "@/data/agents"
import { act, useHub } from "@/data/hub"
import type { Actions, Agent } from "@/data/types"
import { useDraft, useSend } from "@/state/forms"

export function WakeDialog({ agent, open, onClose }: { agent: Agent; open: boolean; onClose: () => void }) {
  const name = useHub((s) => nameOf(s, agent.name))
  const wake = useHub((s) => s.wakes?.find((w) => w.agent === agent.name))
  const box = "wake:" + agent.name
  const [line, setLine] = useDraft(box, "")
  const [shown, setShown] = useState("")
  const [round, setRound] = useState(0)
  const { note, sending, say, send } = useSend(box)

  useEffect(() => {
    if (!open) return
    setShown("")
    void act("wake", { name: agent.name, what: "show" }).then((r) => setShown(r.said ?? ""), () => setShown("The command could not be read."))
  }, [open, agent.name, round])

  async function run(what: Actions["wake"]["what"], ok: string, command?: string) {
    const done = await send(() => act("wake", { name: agent.name, what, command }), ok, what === "set" ? [box] : [])
    if (done) setRound((n) => n + 1)
  }
  async function copy() {
    const done = await send(() => act("wake", { name: agent.name, what: "text" }))
    if (!done?.said) return
    try {
      await navigator.clipboard.writeText(done.said)
      say({ ok: true, text: `Copied. Paste it into the chat of ${name}.` })
    } catch {
      setShown(done.said)
      say({ ok: false, text: "Copy did not work. Select the text and copy it by hand." })
    }
  }
  function save(e: FormEvent) {
    e.preventDefault()
    if (line.trim()) return void run("set", "Saved.", line.trim())
    say({ ok: false, text: "Write the command first." })
    document.getElementById(box)?.focus()
  }
  const bad = note?.ok === false && !line.trim()
  return (
    <Dialog
      open={open}
      onOpenChange={(on) => {
        if (on) return
        say(null)
        onClose()
      }}
    >
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>Wake {name}</DialogTitle>
          <DialogDescription>Off until you switch it on. Then a silent agent with open work or unread messages is woken by this command, at most 2 at a time. An agent whose session may be open is not started; you get a note. The usual command adds no flag that skips permission questions; a command that somebody typed runs as written.</DialogDescription>
        </DialogHeader>
        <pre tabIndex={0} className="rounded-lg bg-muted p-3 font-mono text-sm wrap-anywhere whitespace-pre-wrap">
          {shown || "Reading..."}
        </pre>
        {wake && !wake.allowed && (
          <div className="flex flex-col gap-1 text-sm">
            <p>The master wants to run this. It runs as you, without any question:</p>
            <pre tabIndex={0} className="rounded-lg bg-muted p-3 font-mono wrap-anywhere whitespace-pre-wrap">
              {wake.command}
            </pre>
          </div>
        )}
        {wake && (
          <p className="text-sm text-muted-foreground">
            {wake.on ? wake.result || "Wakes by itself" : ["Not woken by itself", wake.result].filter(Boolean).join(". ")}
            {wake.tries > 0 && `, try ${wake.tries} of 3`} {wake.last > 0 && <Ago at={wake.last} />}
          </p>
        )}
        <div className="flex flex-wrap gap-2">
          <Button disabled={sending} onClick={() => void run("now", `${name} was woken.`)}>
            Wake now
          </Button>
          <Button variant="outline" disabled={sending} onClick={() => void copy()}>
            Copy wake text
          </Button>
          <Button variant="outline" disabled={sending} onClick={() => void run(wake?.on ? "off" : "on", "Saved.")}>
            {wake?.on ? "Stop waking it by itself" : "Wake it by itself"}
          </Button>
          {wake && !wake.allowed && (
            <Button variant="outline" disabled={sending} onClick={() => void run("allow", "Allowed.", wake.command)}>
              Allow the command of the master
            </Button>
          )}
        </div>
        <form noValidate onSubmit={save} className="contents">
          <Field data-invalid={bad || undefined}>
            <FieldLabel htmlFor={box}>Your own command, one line</FieldLabel>
            <Input id={box} maxLength={1000} autoComplete="off" spellCheck={false} aria-invalid={bad || undefined} value={line} onChange={(e) => setLine(e.target.value)} />
          </Field>
          <SendNote note={note} />
          <DialogFooter>
            <Button variant="ghost" onClick={() => void run("reset", "Saved.")}>
              Usual command
            </Button>
            <Button type="submit" variant="outline" disabled={sending}>
              Save the command
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}
