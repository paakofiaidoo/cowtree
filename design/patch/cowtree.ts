// cowtree: opens the file of ?design=<ticket> and saves it back through cowtree. See design/FORK.md.
import { readComments } from '@open-pencil/scene-graph/comments'

import { makeFigmaFromStore } from '@/app/automation/bridge/figma-factory'
import { createAutomationEvalHandler } from '@/app/automation/bridge/eval-handler'
import { holdsUnkeptEdits } from '@/app/document/close/controller'
import { getActiveEditorStore, type EditorStore } from '@/app/editor/active-store'
import { toast } from '@/app/shell/ui'
import { openFileInNewTab } from '@/app/tabs'

const CHANGED = 'This file changed on disk. Reload it.'

export async function openFromCowtree(): Promise<void> {
  const ticket = new URLSearchParams(location.search).get('design')
  if (!ticket) return
  const address = `/file/${encodeURIComponent(ticket)}`
  const answer = await fetch(address)
  if (!answer.ok) return void toast.error('Open the file again from the Design page of cowtree.')
  const name = decodeURIComponent(answer.headers.get('X-Cowtree-Name') ?? 'design.fig')
  let version = answer.headers.get('X-Cowtree-Version') ?? ''
  let file = new File([await answer.blob()], name)
  let saving = false

  const save = async (data: Blob) => {
    saving = true
    const sent = await fetch(address, { method: 'POST', headers: { 'X-Cowtree-Opened': version }, body: data })
    const said = (await sent.json()) as { version?: string; error?: string }
    saving = false
    if (!sent.ok || !said.version) {
      toast.error(said.error ?? 'The file was not saved.')
      throw new Error(said.error ?? 'The file was not saved.')
    }
    version = said.version
    file = new File([data], name)
  }

  const handle = {
    kind: 'file',
    name,
    getFile: async () => file,
    queryPermission: async () => 'granted',
    requestPermission: async () => 'granted',
    isSameEntry: async (other: unknown) => other === handle,
    createWritable: async () => {
      const parts: BlobPart[] = []
      return new WritableStream<Uint8Array<ArrayBuffer>>({
        write: (part) => void parts.push(part.slice()),
        close: () => save(new Blob(parts))
      })
    }
  } as unknown as FileSystemFileHandle

  await openFileInNewTab(file, { handle })
  void listen(getActiveEditorStore(), ticket, () => (saving ? null : version))
}

type Job = { id: string; code: string }

/** Every comment and reply a person wrote, by id. */
function written(store: EditorStore) {
  return readComments(store.graph)
    .filter((thread) => !thread.deleted)
    .flatMap((thread) => [thread, ...thread.replies].map((said) => ({ said, thread })))
}

/**
 * Takes the commands of agents and runs them on the open document, and tells cowtree about new
 * comments. A long poll with no timer, so a hidden tab stays as fast as a visible one.
 */
async function listen(store: EditorStore, ticket: string, opened: () => string | null): Promise<void> {
  const at = (what: string) => `/${what}/${encodeURIComponent(ticket)}`
  const send = (what: string, data: unknown) =>
    fetch(at(what), { method: 'POST', body: JSON.stringify(data) }).catch(() => null)
  const run = createAutomationEvalHandler(makeFigmaFromStore)
  const known = new Set(written(store).map(({ said }) => said.id))
  let other = ''

  const work = async ({ id, code }: Job) => {
    const clean = !holdsUnkeptEdits(store)
    try {
      const target = { store, pageId: store.state.currentPageId } as Parameters<typeof run>[0]
      const out = (await run(target, { code })) as { result: unknown }
      // A comment a script writes is not the person's, so it wakes nobody.
      for (const { said } of written(store)) known.add(said.id)
      if (clean) await store.saveFigFile()
      await send('live', { id, ok: true, saved: clean, result: JSON.parse(JSON.stringify(out.result ?? null)) })
    } catch (error) {
      await send('live', { id, ok: false, error: error instanceof Error ? error.message : String(error) })
    }
  }

  for (;;) {
    const got = await fetch(`${at('live')}?unsaved=${holdsUnkeptEdits(store) ? 1 : 0}`).then(
      (r) => (r.ok ? (r.json() as Promise<{ version: string; jobs: Job[] }>) : null),
      () => null
    )
    if (!got) {
      await new Promise((done) => setTimeout(done, 3000))
      continue
    }
    const mine = opened()
    if (mine && got.version !== mine) {
      // Twice the same, so a save of our own that crossed this answer is not taken for another's.
      if (other === got.version) toast.error(CHANGED)
      other = other === got.version ? 'told' : other === 'told' ? other : got.version
    } else other = ''
    for (const job of got.jobs) await work(job)
    for (const { said, thread } of written(store)) {
      if (known.has(said.id)) continue
      known.add(said.id)
      const layer = thread.nodeId ? store.graph.getNode(thread.nodeId)?.name : undefined
      await send('comment', { text: said.text, page: thread.pageName, node: thread.nodeId ?? '', layer: layer ?? 'canvas' })
    }
  }
}
