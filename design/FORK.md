# The design editor

[OpenPencil](https://github.com/open-pencil/open-pencil) (MIT), at the tag and commit in `VERSION`. It is not in this repository.

## What we change

- `patch/cowtree.ts`: one new file. It opens the file of `?design=<ticket>`, saves it back through cowtree and says when the file changed on disk.
- `patch/marks.ts`, `MarkButtons.vue`, `ScreenBar.vue`, `ScreenHistory.vue` and `MarkCounts.vue`: new files for the marks on screens (the editor's own statuses). `trim.mjs`
  puts the bar in `EditorCanvas.vue`, the comment history at the bottom of `PropertiesPanel.vue` and the counts in `PagesPanel.vue` and `LayerTreeNodeRow.vue`.
- `patch/play.ts` and `ScreenPlayer.vue`: Play shows one screen as the app shows it. A screen can carry `links` (plugin data, JSON:
  `[{"to": "<screen id>", "at": [left, top, width, height]}]`, the place as parts of the shown layer), and the layer to show carries `view`:
  any text, or the width in the app (`390`) when the layer is a larger picture of a phone.
- `build.sh` adds one line to `src/boot.ts` that loads it.
- `patch/trim.mjs` takes out the AI chat, the Share and Join room buttons (they join rooms over public relays) and fonts from the web, and
  adds the Outfit font of `fonts/` (SIL Open Font License). It stops the build when a place it edits is gone.
- Build: `VITE_OPENPENCIL_CLOUD=off`, no service worker.

## Update

1. Set the new tag and commit in `VERSION`, and `BUNDLE=1`.
2. In `tool/`: `npm install @open-pencil/cli@<version> --omit=optional --omit=peer`.
3. Run `./build.sh`. If `boot.ts` changed, fix the place in `build.sh`.
4. Write the sha256 it prints into `SHA256`, and upload the file to the release `design-<tag>-<BUNDLE>`.

The added file also takes agent commands over a long poll and reports new comments to cowtree. Agent scripts run in the
editor page, so its CSP allows `unsafe-eval`; the page can reach only its own port.
