import { useEffect, type RefObject } from "react"
import { autoScrollForElements } from "@atlaskit/pragmatic-drag-and-drop-auto-scroll/element"
import { attachClosestEdge, extractClosestEdge } from "@atlaskit/pragmatic-drag-and-drop-hitbox/closest-edge"
import { draggable, dropTargetForElements, monitorForElements } from "@atlaskit/pragmatic-drag-and-drop/adapter/element-adapter"
import { combine } from "@atlaskit/pragmatic-drag-and-drop/combine"
import { moveTask } from "@/data/board"
import { holdUpdates } from "@/data/hub"
import type { Stage } from "@/data/types"
import { useSend } from "@/state/forms"
import { flash } from "./flash"

export type Edge = "top" | "bottom" | null

export function dragCard(element: HTMLElement, id: number, setLifted: (v: boolean) => void, setEdge: (e: Edge) => void) {
  return combine(
    draggable({ element, getInitialData: () => ({ task: id }), onDragStart: () => setLifted(true), onDrop: () => setLifted(false) }),
    dropTargetForElements({
      element,
      canDrop: ({ source }) => source.data.task !== id,
      getData: ({ input, element }) => attachClosestEdge({ over: id }, { input, element, allowedEdges: ["top", "bottom"] }),
      onDrag: ({ self }) => setEdge(extractClosestEdge(self.data) as Edge),
      onDragLeave: () => setEdge(null),
      onDrop: () => setEdge(null),
    }),
  )
}

export function dropColumn(element: HTMLElement, cards: HTMLElement, col: Stage, setOver: (v: boolean) => void) {
  return combine(
    dropTargetForElements({ element, getData: () => ({ col }), onDragEnter: () => setOver(true), onDragLeave: () => setOver(false), onDrop: () => setOver(false) }),
    autoScrollForElements({ element: cards }),
  )
}

/** The card that must come after the dropped one; null means the end of the column. */
function cardAfter(over: Element, task: number) {
  let next = over.nextElementSibling as HTMLElement | null
  if (next && Number(next.dataset.task) === task) next = next.nextElementSibling as HTMLElement | null
  return next ? Number(next.dataset.task) : null
}

export function useBoardDrag(board: RefObject<HTMLElement | null>) {
  const { send } = useSend("move")
  useEffect(
    () =>
      combine(
        autoScrollForElements({ element: board.current! }),
        monitorForElements({
          onDragStart: () => holdUpdates(true),
          onDrop: ({ location, source }) => {
            holdUpdates(false)
            const targets = location.current.dropTargets
            const col = targets.find((t) => t.data.col)
            if (!col) return
            const over = targets.find((t) => t.data.over)
            const task = source.data.task as number
            const before = !over ? null : extractClosestEdge(over.data) === "bottom" ? cardAfter(over.element, task) : (over.data.over as number)
            flash.set({ task })
            void send(() => moveTask(task, col.data.col as Stage, before))
          },
        }),
      ),
    [board, send],
  )
}
