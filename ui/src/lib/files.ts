export type ChatFile = { name: string; url: string; kind: "image" | "audio" | "file" }

const LINE = /(?:^|\n)\[file\] ([^\n]*) · [^\n]*[/\\]([0-9a-f]{32}\.([a-z0-9]+))(?=\n|$)/g

/** A message names each of its files in a line of its own; the page shows the file in place of the line. */
export function splitFiles(full: string): { text: string; files: ChatFile[] } {
  const files: ChatFile[] = []
  const text = full.replace(LINE, (_, name: string, stored: string, ext: string) => {
    const kind = /^(png|jpg|gif|webp)$/.test(ext) ? "image" : /^(webm|ogg|m4a)$/.test(ext) ? "audio" : "file"
    files.push({ name, url: "/file/" + stored, kind })
    return ""
  })
  return { text: text.trim(), files }
}
