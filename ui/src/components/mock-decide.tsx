import { useState, type FormEvent } from "react"
import { unsent } from "@/components/mock-drafts"
import { SendNote } from "@/components/send-note"
import { Button } from "@/components/ui/button"
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Textarea } from "@/components/ui/textarea"
import { toast } from "@/components/ui/toast"
import { nameOf } from "@/data/agents"
import { act, useHub } from "@/data/hub"
import type { Mock } from "@/data/types"
import { useDraft, useSend } from "@/state/forms"

/** The button and its short box. The note is not required. */
export function DisapproveButton({ mock }: { mock: Mock }) {
  const [open, setOpen] = useState(false)
  const who = useHub((s) => nameOf(s, mock.agent))
  const box = `mock${mock.id}-wrong`
  const [text, setText] = useDraft(box, "")
  const { note, sending, say, send } = useSend(`mock${mock.id}-disapprove`)
  const close = () => {
    say(null)
    setOpen(false)
  }
  async function save(e: FormEvent) {
    e.preventDefault()
    if (!(await send(() => act("mock", { id: mock.id, what: "disapprove", text: text.trim() }), "", [box]))) return
    toast.add({ title: `Disapproved. ${who} was told.`, type: "success" })
    setOpen(false)
  }
  return (
    <>
      <Button variant="destructive" data-disapprove={mock.id} onClick={() => setOpen(true)}>
        Disapprove
      </Button>
      <Dialog open={open} onOpenChange={(on) => !on && close()}>
        <DialogContent>
          <form noValidate onSubmit={(e) => void save(e)} className="contents">
            <DialogHeader>
              <DialogTitle>What is wrong?</DialogTitle>
              <DialogDescription>
                {mock.title}, version {mock.version}. {who} gets your note.
              </DialogDescription>
            </DialogHeader>
            <Field>
              <FieldLabel htmlFor={box}>Note (not required)</FieldLabel>
              <Input id={box} maxLength={20000} autoComplete="off" value={text} onChange={(e) => setText(e.target.value)} />
              <FieldDescription>One line is enough.</FieldDescription>
              <SendNote note={note} />
            </Field>
            <DialogFooter>
              <Button variant="outline" onClick={close}>
                Cancel
              </Button>
              <Button type="submit" variant="destructive" disabled={sending}>
                Disapprove
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </>
  )
}

/** A box for what must change. Screen notes that wait go with it, so the box may stay empty then. */
function ChangesButton({ mock }: { mock: Mock }) {
  const [open, setOpen] = useState(false)
  const who = useHub((s) => nameOf(s, mock.agent))
  const box = `mock${mock.id}-text`
  const [text, setText] = useDraft(box, "")
  const { note, sending, say, send } = useSend(`mock${mock.id}-changes`)
  const notes = unsent(mock) > 0
  const close = () => {
    say(null)
    setOpen(false)
  }
  async function save(e: FormEvent) {
    e.preventDefault()
    if (!text.trim() && !notes) return say({ ok: false, text: "Write what must change first." })
    if (!(await send(() => act("mock", { id: mock.id, what: "changes", text: text.trim() }), "", [box]))) return
    toast.add({ title: `Sent to ${who}. It is in your chat.`, type: "success" })
    setOpen(false)
  }
  return (
    <>
      <Button variant="outline" data-changes={mock.id} onClick={() => setOpen(true)}>
        Ask for changes
      </Button>
      <Dialog open={open} onOpenChange={(on) => !on && close()}>
        <DialogContent>
          <form noValidate onSubmit={(e) => void save(e)} className="contents">
            <DialogHeader>
              <DialogTitle>What must change?</DialogTitle>
              <DialogDescription>
                {mock.title}, version {mock.version}. {who} gets your words.
              </DialogDescription>
            </DialogHeader>
            <Field>
              <FieldLabel htmlFor={box + "-card"}>Your note</FieldLabel>
              <Textarea id={box + "-card"} maxLength={20000} value={text} onChange={(e) => setText(e.target.value)} />
              <SendNote note={note} />
            </Field>
            <DialogFooter>
              <Button variant="outline" onClick={close}>
                Cancel
              </Button>
              <Button type="submit" disabled={sending}>
                Send
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>
    </>
  )
}

/** Approve and Ask for changes, for a card. Disapprove is in the big view. */
export function MockDecide({ mock }: { mock: Mock }) {
  const who = useHub((s) => nameOf(s, mock.agent))
  const { note, sending, send } = useSend(`mock${mock.id}-approve`)
  if (mock.gone)
    return (
      <div className="flex flex-col gap-2">
        <div>
          <Button variant="outline" disabled={sending} onClick={() => void send(() => act("mock", { id: mock.id, what: "disapprove", text: "file gone" }), `Dismissed. ${who} was told.`)}>
            Dismiss
          </Button>
        </div>
        <SendNote note={note} />
      </div>
    )
  return (
    <div className="flex flex-col gap-2">
      <div className="flex flex-wrap gap-2">
        <Button disabled={sending} onClick={() => void send(() => act("mock", { id: mock.id, what: "approve", text: "" }), `Approved. ${who} was told.`)}>
          Approve
        </Button>
        <ChangesButton mock={mock} />
      </div>
      <SendNote note={note} />
    </div>
  )
}
