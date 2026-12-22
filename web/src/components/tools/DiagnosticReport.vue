<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { downloadDiagnostic } from '@/api/client'
import { uploadErrorText } from '@/lib/uploadError'
import Button from '@/components/ui/Button.vue'
import ErrorNote from '@/components/ui/ErrorNote.vue'
import { Download, Loader2 } from 'lucide-vue-next'

const { t } = useI18n()
const downloading = ref(false)
const error = ref('')

async function download() {
  if (downloading.value) return
  downloading.value = true
  error.value = ''
  try {
    await downloadDiagnostic()
  } catch (e) {
    error.value = uploadErrorText(e, t('fileSlot.downloadFailed'))
  } finally {
    downloading.value = false
  }
}
</script>

<template>
  <div class="space-y-3">
    <div class="flex flex-wrap items-center gap-x-4 gap-y-3">
      <Button variant="outline" :aria-disabled="downloading" :class="downloading && 'opacity-50'" @click="download">
        <Loader2 v-if="downloading" class="h-4 w-4 animate-spin" />
        <Download v-else class="h-4 w-4" />
        {{ $t('tools.diagnostic') }}
      </Button>
      <p class="min-w-0 max-w-prose flex-1 basis-64 text-balance text-sm text-muted-foreground">{{ $t('tools.diagnosticNote') }}</p>
    </div>
    <ErrorNote v-if="error">{{ error }}</ErrorNote>
  </div>
</template>
