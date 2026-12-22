<script setup lang="ts">
import { nextTick } from 'vue'
import Button from '@/components/ui/Button.vue'
import ErrorNote from '@/components/ui/ErrorNote.vue'

/** What could not be read from the console, and a button to read it again. */
const props = defineProps<{ retry: () => Promise<unknown> }>()

/** This note leaves while the console is asked again: when a new one comes, its button has the focus back. */
async function again() {
  await props.retry()
  await nextTick()
  if (document.activeElement === document.body) document.querySelector<HTMLElement>('[data-retry]')?.focus()
}
</script>

<template>
  <div class="flex flex-wrap items-center gap-3">
    <ErrorNote class="min-w-0 flex-1 basis-64"><slot /></ErrorNote>
    <Button variant="outline" data-retry @click="again">{{ $t('common.retry') }}</Button>
  </div>
</template>
