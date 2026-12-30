import { toast } from "@/components/ui/toast"
import { openDesign } from "@/data/design"

export const open = (path: string, mock = 0) => openDesign(path, mock).catch((e: Error) => toast.add({ title: e.message, type: "error" }))
