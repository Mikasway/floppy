<script setup lang="ts">
import { nextTick, ref } from 'vue'
import Button from '@/components/ui/Button.vue'
import ErrorNote from '@/components/ui/ErrorNote.vue'

/** What could not be read from the console, and a button to read it again. */
const props = defineProps<{ retry: () => Promise<unknown> }>()

const note = ref<HTMLElement>()

/** This note leaves while the console is asked again: when a new one comes, its button has the focus back. */
async function again() {
  // Another list of the page may have its own.
  const place = note.value?.parentElement
  await props.retry()
  await nextTick()
  if (document.activeElement === document.body) place?.querySelector<HTMLElement>(':scope > div > [data-retry]')?.focus()
}
</script>

<template>
  <div ref="note" class="flex flex-wrap items-center gap-3">
    <ErrorNote class="min-w-0 flex-1 basis-64"><slot /></ErrorNote>
    <Button variant="outline" data-retry @click="again">{{ $t('common.retry') }}</Button>
  </div>
</template>
