import { useEffect, useRef, useState } from "react"
import { ArrowLeftIcon } from "lucide-react"
import { DisapproveButton } from "@/components/mock-decide"
import { Page, PageHead } from "@/components/page-head"
import { SendNote } from "@/components/send-note"
import { Ago } from "@/components/time"
import { Button } from "@/components/ui/button"
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog"
import { Empty, EmptyDescription, EmptyHeader, EmptyTitle } from "@/components/ui/empty"
import { Skeleton } from "@/components/ui/skeleton"
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { AllMocks, Big, ToApprove } from "../later/mocks-page"
import { open } from "./open"
import { view, type DesignTab } from "@/state/view"
import { nameOf } from "@/data/agents"
import { designOf, editing, fileName, folderName, hasUnsaved, openMockDesign, saveOpen, submitDesign, useDesigns } from "@/data/design"
import { useHub } from "@/data/hub"
import type { Mock } from "@/data/types"
import { useSend } from "@/state/forms"

/** The answer of the person, above the open design. Marks and comments are made in the editor itself. */
function Answer({ mock: m, file }: { mock: Mock; file: string }) {
  const who = useHub((s) => nameOf(s, m.agent))
  const { note, sending, say, send } = useSend(`mock${m.id}-design`)
  async function press(what: "send" | "approve") {
    const done = await send(() => submitDesign(file, m.id, what))
    if (!done) return
    const sent = done.said.startsWith("sent #")
    say({ ok: true, text: what === "approve" ? `Approved. ${who} was told.` : sent ? `Sent to ${who}. It is in your chat.` : done.said })
  }
  return (
    <>
      <SendNote note={note} />
      <Button disabled={sending} onClick={() => void press("send")}>
        {sending ? "Sending" : "Submit my notes"}
      </Button>
      {m.status === "open" && (
        <>
          <Button variant="outline" disabled={sending} onClick={() => void press("approve")}>
            Approve
          </Button>
          <DisapproveButton mock={m} />
        </>
      )}
    </>
  )
}

type Leave = "close" | "reload"

/** Edits that are not in the file are never dropped without a word. */
function Unsaved({ name, open, onStay, onLeave }: { name: string; open: boolean; onStay: () => void; onLeave: () => void }) {
  const { note, sending, say, send } = useSend("design-leave")
  const stay = () => {
    say(null)
    onStay()
  }
  async function save() {
    const saved = await send(async () => {
      if (!(await saveOpen())) throw new Error("The file was not saved. Look at the editor.")
      return true
    })
    if (saved) onLeave()
  }
  return (
    <Dialog open={open} onOpenChange={(on) => !on && stay()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Save your edits?</DialogTitle>
          <DialogDescription>{name} has edits that are not saved.</DialogDescription>
        </DialogHeader>
        <SendNote note={note} />
        <DialogFooter>
          <Button variant="outline" disabled={sending} onClick={stay}>
            Go on editing
          </Button>
          <Button variant="destructive" disabled={sending} onClick={onLeave}>
            Drop the edits
          </Button>
          <Button disabled={sending} onClick={() => void save()}>
            {sending ? "Saving" : "Save"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

/** Stays mounted on every page while a file is open, so it keeps its edits and takes agent changes. */
export function Editor({ file, shown }: { file: string; shown: boolean }) {
  const url = editing.use((e) => e.url)
  const spot = editing.use((e) => e.spot)
  const frame = useRef<HTMLIFrameElement>(null)
  const id = editing.use((e) => e.mock)
  const designs = useDesigns()
  const beside = designs?.files.find((f) => f.path === file)?.mocks
  const mock = useHub((s) => s.mocks.find((m) => m.id === id) ?? s.mocks.filter((m) => m.status === "open" && beside?.includes(m.id)).sort((a, b) => b.id - a.id)[0])
  // The answer stays on the screen after it was given.
  const answered = mock?.id ?? 0
  useEffect(() => {
    if (!id && answered) editing.set({ mock: answered })
  }, [id, answered])
  const [leave, setLeave] = useState<Leave | null>(null)
  const go = (to: Leave) => (to === "close" ? editing.set({ file: "", url: "", spot: null, mock: 0 }) : void open(file, answered))
  const ask = async (to: Leave) => ((await hasUnsaved()) ? setLeave(to) : go(to))
  useEffect(() => {
    if (spot) frame.current?.contentWindow?.postMessage({ cowtree: "show", ...spot }, new URL(url).origin)
  }, [spot, url])
  return (
    <div className={shown ? "flex min-h-0 flex-1 flex-col" : "hidden"}>
      <div className="flex flex-wrap items-center gap-2 p-2">
        <Button variant="ghost" onClick={() => void ask("close")}>
          <ArrowLeftIcon data-icon="inline-start" />
          Design
        </Button>
        <h1 className="min-w-24 flex-1 truncate text-lg font-bold">{mock ? mock.title : fileName(file)}</h1>
        {mock && <Answer key={mock.id} mock={mock} file={file} />}
        <Button variant="outline" onClick={() => void ask("reload")}>
          Reload from disk
        </Button>
      </div>
      <iframe
        ref={frame}
        data-design
        key={url}
        src={url}
        title={"Design editor: " + fileName(file)}
        sandbox="allow-scripts allow-same-origin allow-downloads allow-popups allow-modals"
        allow="clipboard-read; clipboard-write; local-fonts"
        className="min-h-0 w-full flex-1 border-t bg-white"
      />
      <Unsaved
        name={fileName(file)}
        open={!!leave}
        onStay={() => setLeave(null)}
        onLeave={() => {
          setLeave(null)
          if (leave) go(leave)
        }}
      />
    </div>
  )
}

/** A mock with a design opens in the editor. The page of the mock is only for mocks without one. */
function MockView({ mock }: { mock: Mock }) {
  const designs = useDesigns()
  const path = designOf(designs, mock.id)?.path
  const [error, setError] = useState("")
  useEffect(() => {
    if (!path) return
    openMockDesign(path, mock.id).then(
      () => view.set({ mock: 0 }),
      (e: Error) => setError(e.message),
    )
  }, [path, mock.id])
  if (designs && !designs.failed && !path) return <Big mock={mock} />
  if (designs?.failed)
    return (
      <Page>
        <PageHead title={mock.title} text="The design files could not be read. Trying again." />
      </Page>
    )
  if (!error)
    return (
      <Page>
        <Skeleton className="h-96 w-full" />
      </Page>
    )
  return (
    <Page>
      <PageHead title={mock.title} text={error} />
      <div>
        <Button onClick={() => view.set({ mock: 0 })}>Go back</Button>
      </div>
    </Page>
  )
}

export function DesignPage() {
  const mocks = useHub((x) => x.mocks)
  const id = view.use((v) => v.mock)
  const mock = mocks.find((m) => m.id === id)
  const tab = view.use((v) => v.designTab)
  if (mock) return <MockView key={mock.id} mock={mock} />
  const waiting = mocks.filter((m) => m.status === "open").length
  return (
    <Page>
      <PageHead title="Design" text="Screens and design files. What waits for your answer is first." />
      <Tabs value={tab} onValueChange={(v) => view.set({ designTab: v as DesignTab })} orientation="vertical" className="flex-col gap-4 md:flex-row">
        <TabsList className="w-full shrink-0 self-start md:w-44">
          <TabsTrigger value="approve">To approve {waiting > 0 && waiting}</TabsTrigger>
          <TabsTrigger value="files">Files</TabsTrigger>
          <TabsTrigger value="all">All mocks</TabsTrigger>
        </TabsList>
        <TabsContent value="approve" className="flex min-w-0 flex-col gap-4">
          <ToApprove />
        </TabsContent>
        <TabsContent value="files" className="flex min-w-0 flex-col gap-4">
          <Files />
        </TabsContent>
        <TabsContent value="all" className="flex min-w-0 flex-col gap-4">
          <AllMocks />
        </TabsContent>
      </Tabs>
    </Page>
  )
}

function Files() {
  const designs = useDesigns()
  const s = useHub((x) => x)
  return (
    <>
      {!designs ? (
        <Skeleton className="h-40 w-full" />
      ) : designs.failed ? (
        <p className="text-sm text-muted-foreground">The design files could not be read. Trying again.</p>
      ) : !designs.installed ? (
        <Empty>
          <EmptyHeader>
            <EmptyTitle>The design editor is not installed</EmptyTitle>
            <EmptyDescription>Run: cowtree design install</EmptyDescription>
          </EmptyHeader>
        </Empty>
      ) : designs.files.length === 0 ? (
        <Empty>
          <EmptyHeader>
            <EmptyTitle>No design files yet</EmptyTitle>
            <EmptyDescription>Put a .fig file in the folder of a mock.</EmptyDescription>
          </EmptyHeader>
        </Empty>
      ) : (
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>File</TableHead>
              <TableHead className="hidden sm:table-cell">Folder</TableHead>
              <TableHead className="hidden sm:table-cell">Size</TableHead>
              <TableHead />
            </TableRow>
          </TableHeader>
          <TableBody>
            {designs.files.map((f) => (
              <TableRow key={f.path}>
                <TableCell className="font-semibold break-all whitespace-normal">{fileName(f.path)}</TableCell>
                <TableCell className="hidden text-muted-foreground sm:table-cell">{folderName(f.path)}</TableCell>
                <TableCell className="hidden sm:table-cell">{(f.size / 2 ** 20).toFixed(1)} MB</TableCell>
                <TableCell className="text-right">
                  <Button onClick={() => void open(f.path)}>Open</Button>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
      {!!designs?.changes.length && (
        <section className="flex flex-col gap-2">
          <h2 className="font-bold">Changes</h2>
          <ul className="flex flex-col gap-1 text-sm">
            {designs.changes.map((c, i) => {
              const [path, ...what] = c.what.split(": ")
              return (
                <li key={i} className="break-words">
                  <span className="font-semibold">{c.who === "user" ? "You" : nameOf(s, c.who)}</span>, {fileName(path)}: {what.join(": ")} <Ago at={c.at} />
                </li>
              )
            })}
          </ul>
        </section>
      )}
    </>
  )
}
