import { Ago } from "@/components/time"
import { useHub } from "@/data/hub"

export function BackupLine() {
  const b = useHub((s) => s.backup)
  if (!b) return null
  if (!b.at) return <p className="text-sm text-muted-foreground">Papers backup: not run yet.</p>
  return (
    <p className={b.error ? "text-sm text-destructive" : "text-sm text-muted-foreground"}>
      {b.error ? `Papers backup failed: ${b.error}` : `Papers backup: ${b.files} files`}
      {b.left?.length ? `, ${b.left.length} left out as secret or too big` : ""} · <Ago at={b.at} />
    </p>
  )
}
