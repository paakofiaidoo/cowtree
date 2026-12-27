import { useEffect, useRef } from "react"
import { ArrowLeftIcon } from "lucide-react"
import { Page, PageHead } from "@/components/page-head"
import { Ago } from "@/components/time"
import { Button } from "@/components/ui/button"
import { Empty, EmptyDescription, EmptyHeader, EmptyTitle } from "@/components/ui/empty"
import { Skeleton } from "@/components/ui/skeleton"
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { AllMocks, Big, ToApprove } from "../later/mocks-page"
import { open } from "./open"
import { view, type DesignTab } from "@/state/view"
import { nameOf } from "@/data/agents"
import { editing, fileName, folderName, useDesigns } from "@/data/design"
import { useHub } from "@/data/hub"

/** Stays mounted on every page while a file is open, so it keeps its edits and takes agent changes. */
export function Editor({ file, shown }: { file: string; shown: boolean }) {
  const url = editing.use((e) => e.url)
  const spot = editing.use((e) => e.spot)
  const frame = useRef<HTMLIFrameElement>(null)
  useEffect(() => {
    if (spot) frame.current?.contentWindow?.postMessage({ cowtree: "show", ...spot }, new URL(url).origin)
  }, [spot, url])
  return (
    <div className={shown ? "flex min-h-0 flex-1 flex-col" : "hidden"}>
      <div className="flex flex-wrap items-center gap-2 p-2">
        <Button variant="ghost" onClick={() => editing.set({ file: "", url: "", spot: null })}>
          <ArrowLeftIcon data-icon="inline-start" />
          Design
        </Button>
        <h1 className="min-w-0 flex-1 truncate text-lg font-bold">{fileName(file)}</h1>
        <Button variant="outline" onClick={() => void open(file)}>
          Reload from disk
        </Button>
      </div>
      <iframe
        ref={frame}
        key={url}
        src={url}
        title={"Design editor: " + fileName(file)}
        sandbox="allow-scripts allow-same-origin allow-downloads allow-popups allow-modals"
        allow="clipboard-read; clipboard-write; local-fonts"
        className="min-h-0 w-full flex-1 border-t bg-white"
      />
    </div>
  )
}

export function DesignPage() {
  const mocks = useHub((x) => x.mocks)
  const id = view.use((v) => v.mock)
  const mock = mocks.find((m) => m.id === id)
  const tab = view.use((v) => v.designTab)
  if (mock) return <Big key={mock.id} mock={mock} />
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
