// What cowtree takes out of the editor: its own chat and AI, sharing over public relays, and fonts from the web.
import fs from 'node:fs'
const edit = (file, from, to) => {
  const text = fs.readFileSync(file, 'utf8')
  if (!text.includes(from)) throw new Error(`${file} changed: see design/FORK.md`)
  fs.writeFileSync(file, text.replaceAll(from, to))
}
for (const file of ['src/components/PropertiesPanel.vue', 'src/components/MobileDrawer.vue']) edit(file, '<ChatPanel />', '')
edit('src/app/editor/fonts/index.ts', 'DEFAULT_ONLINE_FONTS = true', 'DEFAULT_ONLINE_FONTS = false')
edit('src/app/editor/fonts/index.ts', "'op-online-fonts-enabled'", "'cowtree-online-fonts'")
edit('packages/core/src/text/font/bundled.ts', "  'Noto Naskh Arabic|Regular':", "  ...Object.fromEntries(INTER_WEIGHTS.map((weight) => [`Outfit|${weight}`, '/Outfit.woff2'])),\n  'Noto Naskh Arabic|Regular':")
fs.appendFileSync('src/app.css', '\n[data-test-id="collab-share-button"], [data-test-id="properties-tab-ai"] { display: none !important; }\n')
