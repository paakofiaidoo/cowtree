import type { ReactNode } from "react"
import { cn } from "cn"
import { ArrowRightIcon } from "lucide-react"
import { Button } from "@/components/ui/button"

type Props = { title: string; more?: string; onMore?: () => void; className?: string; children: ReactNode }

/** Stands on the open page, without a box: only what waits for the person has one. */
export function Widget({ title, more = "See all", onMore, className, children }: Props) {
  return (
    <section data-widget={title} aria-label={title} className={cn("flex min-w-0 flex-col gap-3", className)}>
      <header className="flex h-8 items-center justify-between gap-3">
        <h2 className="text-lg font-bold">{title}</h2>
        {onMore && (
          <Button variant="ghost" size="sm" className="-mr-2.5 text-muted-foreground" aria-label={`${more}: ${title}`} onClick={onMore}>
            {more}
            <ArrowRightIcon data-icon="inline-end" />
          </Button>
        )}
      </header>
      {children}
    </section>
  )
}

export const None = ({ children }: { children: ReactNode }) => <p className="text-sm text-muted-foreground">{children}</p>
