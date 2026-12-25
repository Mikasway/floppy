<script setup lang="ts">
import { onMounted, onActivated, onDeactivated, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { listGameSaves, downloadGameSave, deleteGameSave, type GameFile, type GameRef } from '@/api/client'
import { uploadGameSave } from '@/api/gameUpload'
import { uploadErrorText } from '@/lib/uploadError'
import ErrorNote from '@/components/ui/ErrorNote.vue'
import { confirm } from '@/lib/confirm'
import { keepingFocus } from '@/lib/focus'
import { formatSize, formatRelativeTime as formatWhen } from '@/lib/format'
import Button from '@/components/ui/Button.vue'
import GameCopies from '@/components/game/GameCopies.vue'
import { saveWarning } from '@/lib/saveWarning'
import { Save, Upload, Download, Trash2, TriangleAlert } from 'lucide-vue-next'

const props = defineProps<{ game: GameRef; version?: number }>()
const emit = defineEmits<{ changed: [] }>()
const { t } = useI18n()

const entries = ref<GameFile[]>([])
const loading = ref(true)
const error = ref<string | null>(null)
const uploadError = ref('')
const busy = ref(false)
const warning = ref<string | null>(null)
const input = ref<HTMLInputElement | null>(null)

const isActive = ref(true)
onActivated(() => { isActive.value = true })
onDeactivated(() => { isActive.value = false })

let lastLoad = 0

/** `silent` leaves the list on screen while it is read again, and when it cannot be: what is below does not move. */
async function load(silent = false) {
  const mine = ++lastLoad
  if (!silent) loading.value = true
  error.value = null
  try {
    const found = await listGameSaves(props.game)
    if (mine === lastLoad) entries.value = found
  } catch {
    if (mine !== lastLoad) return
    if (silent) uploadError.value = t('game.loadSavesFailed')
    else error.value = t('game.loadSavesFailed')
  } finally {
    if (mine === lastLoad) loading.value = false
  }
}

/** The save is another one: what was said of the one before no longer stands. */
async function onGivenBack() {
  warning.value = null
  uploadError.value = ''
  await load(true)
  emit('changed')
}

async function picked(event: Event) {
  const el = event.target as HTMLInputElement
  const file = el.files?.[0]
  el.value = ''
  if (!file) return
  busy.value = true
  uploadError.value = ''
  warning.value = null
  try {
    const result = await uploadGameSave(props.game, file)
    warning.value = saveWarning(result.resumeCores)
    await load()
    emit('changed')
  } catch (e) {
    uploadError.value = uploadErrorText(e, t('game.uploadFailed'))
  } finally {
    busy.value = false
  }
}

async function onDownload(f: GameFile) {
  try {
    await downloadGameSave(props.game, f.name)
  } catch { error.value = t('game.downloadFailed') }
}

async function onDelete(f: GameFile) {
  if (!await confirm({ title: t('game.deleteFileTitle', { name: f.name }), confirmLabel: t('common.delete'), destructive: true })) return
  busy.value = true
  error.value = null
  uploadError.value = ''
  try {
    await deleteGameSave(props.game, f.name)
    await load()
    emit('changed')
  } catch {
    error.value = t('game.deleteFailed')
  } finally {
    busy.value = false
  }
}

onMounted(() => load())
</script>

<template>
  <div class="space-y-3">
    <input ref="input" type="file" class="hidden" @change="picked" />
    <Teleport v-if="isActive" to="#game-tab-actions">
      <Button variant="outline" size="sm" :disabled="busy" @click="input?.click()">
        <Upload class="h-4 w-4 mr-1.5" /> {{ $t('common.upload') }}
      </Button>
    </Teleport>

    <ErrorNote v-if="uploadError">{{ uploadError }}</ErrorNote>

    <div
      v-if="warning"
      class="flex items-start gap-3 rounded-lg border border-warn/50 bg-warn/10 px-4 py-3 text-sm text-foreground"
      role="status"
    >
      <TriangleAlert class="h-4 w-4 mt-0.5 shrink-0 text-warn" />
      <span>{{ warning }}</span>
    </div>

    <p v-if="loading" class="text-base text-foreground/75 py-8 text-center">{{ $t('common.loading') }}</p>
    <div v-else-if="error" class="py-8 text-center space-y-2">
      <p class="text-destructive">{{ error }}</p>
      <Button variant="outline" size="sm" @click="load()">{{ $t('common.retry') }}</Button>
    </div>
    <p v-else-if="!entries.length" class="text-base text-foreground/75 py-8 text-center">{{ $t('game.noSaves') }}</p>

    <div v-else class="space-y-2">
      <div
        v-for="f in entries"
        :key="f.name"
        class="flex flex-wrap sm:flex-nowrap items-center gap-3 max-sm:gap-y-1 px-4 py-3 rounded-lg border border-border bg-card"
      >
        <div class="flex items-center justify-center h-9 w-9 rounded-lg bg-accent/15 shrink-0">
          <Save class="h-4 w-4 text-accent" />
        </div>
        <div class="flex-1 min-w-0">
          <div class="text-base font-semibold text-foreground truncate max-sm:whitespace-normal max-sm:break-words">{{ f.name }}</div>
          <div class="text-sm text-foreground/60">
            {{ formatSize(f.size) }}<template v-if="formatWhen(f.modified)"> &middot; {{ formatWhen(f.modified) }}</template>
          </div>
        </div>
        <div class="flex gap-1.5 shrink-0 max-sm:w-full max-sm:justify-end max-sm:-mb-2 max-sm:-mr-3">
          <button
            class="p-2 rounded text-foreground/70 hover:bg-muted hover:text-foreground disabled:opacity-40"
            :disabled="busy"
            :title="$t('common.download')"
            @click="onDownload(f)"
          >
            <Download class="h-4 w-4" />
          </button>
          <button
            class="p-2 rounded text-foreground/70 hover:bg-destructive/10 hover:text-destructive disabled:opacity-40"
            :disabled="busy"
            :title="$t('common.delete')"
            @click="keepingFocus(() => onDelete(f))"
          >
            <Trash2 class="h-4 w-4" />
          </button>
        </div>
      </div>
    </div>

    <GameCopies :game="game" kind="save" :version="version" @given-back="onGivenBack" />
  </div>
</template>
