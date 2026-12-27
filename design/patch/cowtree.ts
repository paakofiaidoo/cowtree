// cowtree: opens the file of ?design=<ticket> and saves it back through cowtree. See design/FORK.md.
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

  const save = async (data: Blob) => {
    const sent = await fetch(address, { method: 'POST', headers: { 'X-Cowtree-Opened': version }, body: data })
    const said = (await sent.json()) as { version?: string; error?: string }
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

  const watch = setInterval(async () => {
    const now = await fetch(`/version/${encodeURIComponent(ticket)}`).then((r) => r.json() as Promise<{ version?: string }>, () => null)
    if (now?.version && now.version !== version) {
      clearInterval(watch)
      toast.error(CHANGED)
    }
  }, 5000)
}
