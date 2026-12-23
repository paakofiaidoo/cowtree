import type { ReactNode } from "react"
import { cn } from "cn"

export const Page = ({ children, className }: { children: ReactNode; className?: string }) => (
  <div className="min-h-0 flex-1 overflow-y-auto scrollbar-thin">
    <div className={cn("mx-auto flex max-w-[84rem] flex-col gap-6 px-4 pt-5 pb-10 md:px-8 md:pt-8", className)}>{children}</div>
  </div>
)

export function PageHead({ title, text, children }: { title: string; text: ReactNode; children?: ReactNode }) {
  return (
    <header className="flex flex-wrap items-start justify-between gap-x-6 gap-y-4">
      <div className="min-w-0">
        <h1 className="text-2xl font-bold tracking-tight md:text-3xl">{title}</h1>
        <p className="max-w-prose pt-1 text-muted-foreground">{text}</p>
      </div>
      {children && <div className="flex flex-wrap items-center gap-2">{children}</div>}
    </header>
  )
}
