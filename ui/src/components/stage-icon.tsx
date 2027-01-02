import {
  BanIcon,
  CircleCheckIcon,
  CircleDashedIcon,
  CircleDotIcon,
  CircleIcon,
  CircleQuestionMarkIcon,
  CircleXIcon,
  FlaskConicalIcon,
  HandIcon,
  HourglassIcon,
  ListChecksIcon,
  PencilRulerIcon,
  type LucideIcon,
} from "lucide-react"
import { cn } from "cn"
import type { Stage } from "@/data/types"

const ICON: Record<Stage, LucideIcon> = {
  backlog: CircleDashedIcon,
  todo: CircleIcon,
  mocking: PencilRulerIcon,
  approval: HandIcon,
  questions: CircleQuestionMarkIcon,
  progress: CircleDotIcon,
  failed: CircleXIcon,
  check: HourglassIcon,
  needtest: ListChecksIcon,
  testing: FlaskConicalIcon,
  blocked: BanIcon,
  done: CircleCheckIcon,
}

export function StageIcon({ stage, className }: { stage: Stage; className?: string }) {
  const Icon = ICON[stage]
  return <Icon data-stage={stage} aria-hidden="true" className={cn("size-4.5 shrink-0 text-stage", className)} strokeWidth={2.25} />
}
