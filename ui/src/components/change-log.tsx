import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog"
import { Button } from "@/components/ui/button"
import log from "../../../CHANGELOG.md?raw"

const VERSIONS = log
  .split("\n## ")
  .slice(1)
  .map((part) => {
    const [head, ...lines] = part.split("\n")
    const [version, date] = head.split(" — ")
    return { version, date, changes: lines.filter((l) => l.startsWith("- ")).map((l) => l.slice(2)) }
  })

export function ChangeLog({ version, className }: { version: string; className?: string }) {
  return (
    <Dialog>
      <DialogTrigger render={<Button variant="link" size="sm" className={className} />}>Version {version}, what changed</DialogTrigger>
      <DialogContent nestedOverlay className="flex max-h-[85dvh] flex-col">
        <DialogHeader>
          <DialogTitle>What changed</DialogTitle>
          <DialogDescription>Every version, newest first.</DialogDescription>
        </DialogHeader>
        <div className="flex min-h-0 flex-col gap-4 overflow-y-auto px-1 pr-3" tabIndex={0} role="region" aria-label="Versions">
          {VERSIONS.map((v) => (
            <section key={v.version}>
              <h3 className="font-semibold">
                {v.version} <span className="text-sm font-normal text-muted-foreground">{v.date}</span>
              </h3>
              <ul className="list-disc pl-5 text-sm">
                {v.changes.map((c) => (
                  <li key={c}>{c}</li>
                ))}
              </ul>
            </section>
          ))}
        </div>
      </DialogContent>
    </Dialog>
  )
}
