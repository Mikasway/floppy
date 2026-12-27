<script setup lang="ts">
import { ref, useId } from 'vue'
import { useLibraryImport } from '@/composables/useLibraryImport'
import LibraryPreview from '@/components/tools/LibraryPreview.vue'
import LibraryProgress from '@/components/tools/LibraryProgress.vue'
import Button from '@/components/ui/Button.vue'
import Card from '@/components/ui/Card.vue'
import ErrorNote from '@/components/ui/ErrorNote.vue'
import { FolderOpen, Loader2 } from 'lucide-vue-next'

/** A library made for another console, read by this computer: its pictures and descriptions go to the games that have none. */
const titleId = useId()
const { step, error, plan, total, tally, halt, stopping, busy, take, send, stop, close } = useLibraryImport()
const folderInput = ref<HTMLInputElement>()
/** A phone opens files, and may have no way to open a folder. */
const opensFolders = typeof HTMLInputElement !== 'undefined' && 'webkitdirectory' in HTMLInputElement.prototype

function pick() {
  if (!busy.value) folderInput.value?.click()
}

async function onPicked(event: Event) {
  const input = event.target as HTMLInputElement
  const files = [...(input.files ?? [])]
  // The same folder can be chosen again.
  input.value = ''
  if (files.length) await take(files)
}
</script>

<template>
  <Card role="region" :aria-labelledby="titleId" class="flex flex-col gap-4 p-5">
    <div class="space-y-1">
      <h2 :id="titleId" class="text-lg font-bold">{{ $t('tools.library.title') }}</h2>
      <p class="max-w-prose text-pretty text-sm text-muted-foreground">{{ $t('tools.library.note') }}</p>
    </div>
    <p v-if="!opensFolders" class="text-sm">{{ $t('tools.library.noFolders') }}</p>
    <template v-else>
      <input ref="folderInput" type="file" webkitdirectory class="hidden" @change="onPicked" />
      <div class="flex flex-col min-[480px]:flex-row">
        <Button variant="outline" :aria-disabled="busy" :class="busy && 'opacity-50'" @click="pick">
          <FolderOpen class="h-4 w-4" />
          {{ $t('tools.library.choose') }}
        </Button>
      </div>
      <p class="max-w-prose text-pretty text-sm text-muted-foreground">{{ $t('tools.library.browserNote') }}</p>
    </template>

    <div v-if="step === 'reading'" role="status" class="flex items-start gap-3 text-sm">
      <Loader2 class="mt-0.5 h-4 w-4 shrink-0 animate-spin" />
      <span>{{ $t('tools.library.reading') }}</span>
    </div>
    <ErrorNote v-if="error">{{ error }}</ErrorNote>

    <LibraryPreview v-if="step === 'preview' && plan" :plan="plan" @send="send" @close="close" />
    <!-- One dialog a step: each has the focus when it comes, and is read out. -->
    <LibraryProgress
      v-else-if="step === 'sending' || step === 'done' || step === 'stopped'"
      :key="step"
      :step="step"
      :tally="tally"
      :total="total"
      :halt="halt"
      :stopping="stopping"
      @stop="stop"
      @close="close"
    />
  </Card>
</template>
