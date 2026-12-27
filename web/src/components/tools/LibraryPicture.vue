<script setup lang="ts">
import { onBeforeUnmount } from 'vue'
import { FileText } from 'lucide-vue-next'

/** The picture a game will be given, straight from this computer. */
const props = defineProps<{ file?: File }>()
const url = props.file && URL.createObjectURL(props.file)
onBeforeUnmount(() => { if (url) URL.revokeObjectURL(url) })
</script>

<template>
  <span class="grid h-16 w-16 shrink-0 place-items-center rounded-lg bg-muted">
    <img v-if="url" :src="url" alt="" loading="lazy" decoding="async" class="h-16 w-16 object-contain p-0.5" />
    <FileText v-else class="h-4 w-4 text-muted-foreground" />
  </span>
</template>
