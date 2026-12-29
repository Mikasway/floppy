<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { ImageOff } from 'lucide-vue-next'
import type { GameRef } from '@/api/client'
import { pictureBlob } from '@/api/pictures'

/** One picture on the game's own cart, disc or UMD, as the console draws it: never cut by the page. */
const props = defineProps<{ game: GameRef; id: string; name: string }>()
const url = ref('')
const failed = ref(false)
let left = false

onMounted(async () => {
  try {
    const made = await pictureBlob(props.game, props.id)
    if (left) URL.revokeObjectURL(made)
    else url.value = made
  } catch {
    failed.value = true
  }
})
onBeforeUnmount(() => {
  left = true
  if (url.value) URL.revokeObjectURL(url.value)
})
</script>

<template>
  <span class="grid h-24 w-28 shrink-0 place-items-center rounded-lg bg-muted p-1.5">
    <img v-if="url" :src="url" :alt="name" class="h-full w-full min-h-0 object-contain" />
    <ImageOff v-else-if="failed" class="h-4 w-4 text-muted-foreground" role="img" :aria-label="$t('pictures.noPreview')" />
  </span>
</template>
