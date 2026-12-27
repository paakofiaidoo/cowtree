import { ArrowLeftIcon } from "lucide-react"
import { Page, PageHead } from "@/components/page-head"
import { Ago } from "@/components/time"
import { Button } from "@/components/ui/button"
import { Empty, EmptyDescription, EmptyHeader, EmptyTitle } from "@/components/ui/empty"
import { Skeleton } from "@/components/ui/skeleton"
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table"
import { toast } from "@/components/ui/toast"
import { nameOf } from "@/data/agents"
import { editing, fileName, folderName, openDesign, useDesigns } from "@/data/design"
import { useHub } from "@/data/hub"

export const open = (path: string) => openDesign(path).catch((e: Error) => toast.add({ title: e.message, type: "error" }))

/** Stays mounted on every page while a file is open, so it keeps its edits and takes agent changes. */
export function Editor({ file, shown }: { file: string; shown: boolean }) {
  const url = editing.use((e) => e.url)
  return (
    <div className={shown ? "flex min-h-0 flex-1 flex-col" : "hidden"}>
      <div className="flex flex-wrap items-center gap-2 p-2">
        <Button variant="ghost" onClick={() => editing.set({ file: "", url: "" })}>
          <ArrowLeftIcon data-icon="inline-start" />
          Design
        </Button>
        <h1 className="min-w-0 flex-1 truncate text-lg font-bold">{fileName(file)}</h1>
        <Button variant="outline" onClick={() => void open(file)}>
          Reload from disk
        </Button>
      </div>
      <iframe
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
  const designs = useDesigns()
  const s = useHub((x) => x)
  return (
    <Page>
      <PageHead title="Design" text="Design files that lie beside the mocks. Agents see and change the same files." />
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
    </Page>
  )
}
