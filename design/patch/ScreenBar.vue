<script setup lang="ts">
// cowtree: marks the selected screen as OK or to change. See design/FORK.md.
import { tv } from 'tailwind-variants'

import { useMarks } from '@/app/cowtree/marks'
import theme from '@/theme/figjam/toolbar'
import { floatingSurface } from '@/theme/overlay'

import MarkButtons from './MarkButtons.vue'

const { selected, name, now } = useMarks()
const styles = tv(theme)()
</script>

<template>
  <div
    v-if="selected.length"
    role="toolbar"
    aria-label="Your mark on this screen"
    data-test-id="screen-bar"
    :class="['absolute inset-x-0 bottom-16 z-10 mx-auto w-max', styles.bar(), floatingSurface]"
    @pointerdown.stop
  >
    <span class="max-w-48 shrink-0 truncate px-2 text-xs font-semibold text-surface">{{ name }}</span>
    <span v-if="now === 'again'" class="shrink-0 pe-1 text-xs text-muted">Changed, look again</span>
    <span :class="styles.divider()" />
    <MarkButtons />
  </div>
</template>
