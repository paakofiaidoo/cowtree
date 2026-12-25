import { useEffect, type FormEvent } from "react"
import { SendNote } from "@/components/send-note"
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog"
import { Button } from "@/components/ui/button"
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { toast } from "@/components/ui/toast"
import { nameOf, openWork } from "@/data/agents"
import { act, useHub } from "@/data/hub"
import type { Agent } from "@/data/types"
import { plural } from "@/lib/text"
import { useDraft, useSend } from "@/state/forms"

type Props = { agent: Agent; open: boolean; onClose: (done?: boolean) => void }

export function DeleteDialog({ agent, open, onClose }: Props) {
  const name = useHub((s) => nameOf(s, agent.name))
  const jobs = useHub((s) => openWork(s, agent.name).length)
  const { note, sending, say, send } = useSend("remove:" + agent.name)
  async function remove() {
    if (!(await send(() => act("remove", { name: agent.name })))) return
    toast.add({ title: `${name} is deleted.`, type: "success" })
    onClose(true)
  }
  return (
    <AlertDialog
      open={open}
      onOpenChange={(on) => {
        if (on) return
        say(null)
        onClose()
      }}
    >
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>Delete {name}?</AlertDialogTitle>
          <AlertDialogDescription>
            {agent.active ? "It is working now. " : ""}
            {jobs ? `Its ${plural(jobs, "open task")} will be free for others. ` : "It has no open work. "}
            Its key stops working.
          </AlertDialogDescription>
        </AlertDialogHeader>
        <SendNote note={note} />
        <AlertDialogFooter>
          <AlertDialogCancel>Keep</AlertDialogCancel>
          <AlertDialogAction variant="destructive" disabled={sending} onClick={() => void remove()}>
            Delete
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  )
}

/** The same rule as on the server: one word that a person can say. */
const ALIAS = /^[A-Z][a-z]{1,15}$/

export function AliasDialog({ agent, open, onClose }: Props) {
  const box = "alias:" + agent.name
  const taken = useHub((s) => s.agents.filter((a) => a.name !== agent.name).flatMap((a) => [a.name, a.alias.toLowerCase()]).join(" "))
  const [text, setText] = useDraft(box, agent.alias)
  const { note, sending, say, send } = useSend(box)
  useEffect(() => {
    if (open) setText(agent.alias)
    // Only at the moment it opens: a live update must not touch the typed name.
  }, [open])

  function close() {
    say(null)
    onClose()
  }
  async function save(e: FormEvent) {
    e.preventDefault()
    const alias = text.trim()
    const wrong = !ALIAS.test(alias)
      ? "Use one word of 2 to 16 letters that starts with a capital, like Mara."
      : taken.split(" ").includes(alias.toLowerCase())
        ? `${alias} is taken. Pick another name.`
        : ""
    if (wrong) {
      say({ ok: false, text: wrong })
      document.getElementById(box)?.focus()
      return
    }
    if (alias !== agent.alias) {
      if (!(await send(() => act("alias", { name: agent.name, alias })))) return
      toast.add({ title: `${agent.name} is ${alias} now.`, type: "success" })
    }
    close()
  }
  const bad = note?.ok === false
  return (
    <Dialog open={open} onOpenChange={(on) => !on && close()}>
      <DialogContent>
        <form noValidate onSubmit={save} className="contents">
          <DialogHeader>
            <DialogTitle>Edit name</DialogTitle>
            <DialogDescription>Everybody sees the new name at once. Its seat stays {agent.name}.</DialogDescription>
          </DialogHeader>
          <Field data-invalid={bad || undefined}>
            <FieldLabel htmlFor={box}>First name (required)</FieldLabel>
            <Input id={box} maxLength={16} autoComplete="off" spellCheck={false} aria-invalid={bad || undefined} value={text} onChange={(e) => setText(e.target.value)} />
            {!bad && <FieldDescription>One word, 2 to 16 letters.</FieldDescription>}
            <SendNote note={note} />
          </Field>
          <DialogFooter>
            <Button variant="outline" onClick={close}>
              Keep
            </Button>
            <Button type="submit" disabled={sending}>
              Save name
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}

export function MasterDialog({ agent, open, onClose }: Props) {
  const name = useHub((s) => nameOf(s, agent.name))
  const present = useHub((s) => s.agents.find((a) => a.role === "master"))
  const old = useHub((s) => (present ? nameOf(s, present.name) : ""))
  const { note, sending, say, send } = useSend("role:" + agent.name)
  async function give() {
    if (!(await send(() => act("role", { name: agent.name, role: "master" })))) return
    toast.add({ title: `${name} is the master now.`, type: "success" })
    onClose(true)
  }
  return (
    <AlertDialog
      open={open}
      onOpenChange={(on) => {
        if (on) return
        say(null)
        onClose()
      }}
    >
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>
            Give the master role to {name}
            {name === agent.name ? "" : ` (${agent.name})`}?
          </AlertDialogTitle>
          <AlertDialogDescription>{present ? `The present master ${old} becomes an agent. Its key still works.` : "There is no master now."}</AlertDialogDescription>
        </AlertDialogHeader>
        <SendNote note={note} />
        <AlertDialogFooter>
          <AlertDialogCancel>Cancel</AlertDialogCancel>
          <AlertDialogAction disabled={sending} onClick={() => void give()}>
            Make master
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  )
}
