<script setup lang="ts">
import { onMounted } from 'vue'
import { useFreeSpace } from '@/composables/useFreeSpace'
import { formatSize } from '@/lib/format'

const { free, refresh } = useFreeSpace()
onMounted(refresh)
</script>

<template>
  <span v-if="free !== null" class="text-sm text-muted-foreground tabular-nums whitespace-nowrap">{{ $t('upload.free', { size: formatSize(free) || $t('format.b', { n: 0 }) }) }}</span>
</template>
