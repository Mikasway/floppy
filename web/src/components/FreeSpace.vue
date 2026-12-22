<script setup lang="ts">
import { onMounted } from 'vue'
import { useFreeSpace } from '@/composables/useFreeSpace'
import { formatRoom } from '@/lib/format'

const { free, refresh } = useFreeSpace()
onMounted(refresh)
</script>

<template>
  <span v-if="free !== null" class="text-sm text-muted-foreground tabular-nums whitespace-nowrap">{{ $t('upload.free', { size: formatRoom(free) }) }}</span>
</template>
