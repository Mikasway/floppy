<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { buildPath, request } from '@/api/client'
import Breadcrumbs from '@/components/layout/Breadcrumbs.vue'
import Button from '@/components/ui/Button.vue'

const { t } = useI18n()
const palettes = {
  original: ['#eed499', '#101318'],
  ocean: ['#8fe3ff', '#041426'],
  forest: ['#a8f09c', '#061a0e'],
  ember: ['#ffc98a', '#240e06'],
  plum: ['#f3c4ff', '#1c0a24'],
} as const
type Palette = keyof typeof palettes
type Platform = { tag: string; name: string }

const consoles = ref<Platform[]>([])
const selected = ref('')
const savedPalette = ref<Palette>('original')
const palette = ref<Palette>('original')
const installed = ref('')
const preview = ref('')
const pending = ref<File>()
const input = ref<HTMLInputElement>()
const ready = ref(false)
const busy = ref(false)
const loadingFrame = ref(false)
const error = ref('')
const done = ref('')
let frameRequest: AbortController | undefined
const swatch = computed(() => palettes[palette.value])
const crumbs = computed(() => [{ label: t('dashboard.themes') }])
const frameUrl = () => buildPath('themes', 'frame', selected.value)

function replaceUrl(target: typeof preview, url = '') {
  if (target.value) URL.revokeObjectURL(target.value)
  target.value = url
}

function clearPicked() {
  pending.value = undefined
  replaceUrl(preview)
}

function refusal(status: number) {
  switch (status) {
    case 403: return 'forbidden'
    case 413: return 'tooLarge'
    case 415: return 'invalidPng'
    case 422: return 'dimensions'
    default: return 'themeError'
  }
}

async function loadFrame() {
  frameRequest?.abort()
  const controller = new AbortController()
  frameRequest = controller
  replaceUrl(installed)
  loadingFrame.value = true
  try {
    const response = await request(frameUrl(), { signal: controller.signal }, true)
    if (response.status === 404) return
    if (!response.ok) throw new Error(refusal(response.status))
    const blob = await response.blob()
    if (!controller.signal.aborted) replaceUrl(installed, URL.createObjectURL(blob))
  } catch (reason) {
    if (!controller.signal.aborted) error.value = reason instanceof Error ? reason.message : 'themeError'
  } finally {
    if (!controller.signal.aborted) loadingFrame.value = false
  }
}

async function load() {
  try {
    const response = await request(buildPath('themes'), undefined, true)
    if (!response.ok) throw new Error(refusal(response.status))
    const data: { platforms: Platform[]; palette: Palette } = await response.json()
    consoles.value = data.platforms
    savedPalette.value = palette.value = data.palette
    selected.value = consoles.value[0]?.tag ?? ''
    ready.value = true
  } catch (reason) {
    error.value = reason instanceof Error ? reason.message : 'themeError'
  }
}

watch(selected, () => {
  clearPicked()
  error.value = done.value = ''
  if (selected.value) void loadFrame()
})

function pick(event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  input.value = ''
  if (!file) return
  clearPicked()
  error.value = done.value = ''
  if (file.type !== 'image/png') {
    error.value = 'invalidPng'
    return
  }
  pending.value = file
  replaceUrl(preview, URL.createObjectURL(file))
}

async function change(path: string, init: RequestInit, saved: () => void | Promise<void>) {
  busy.value = true
  error.value = done.value = ''
  try {
    const response = await request(path, init, true)
    if (!response.ok) throw new Error(refusal(response.status))
    await saved()
    if (!error.value) done.value = 'themeSaved'
  } catch (reason) {
    error.value = reason instanceof Error ? reason.message : 'themeError'
  } finally {
    busy.value = false
  }
}

function applyFrame(reset = false) {
  void change(frameUrl(), reset ? { method: 'DELETE' } : {
    method: 'POST', headers: { 'Content-Type': 'image/png' }, body: pending.value,
  }, async () => {
    clearPicked()
    await loadFrame()
  })
}

function applyPalette() {
  void change(buildPath('themes', 'palette', palette.value), { method: 'POST' }, () => {
    savedPalette.value = palette.value
  })
}

function note(key: string) {
  const local = ['forbidden', 'tooLarge', 'invalidPng', 'dimensions', 'themeSaved'].includes(key) ? key : 'themeError'
  return t(`dashboard.${local}`)
}

onMounted(load)
onUnmounted(() => {
  frameRequest?.abort()
  clearPicked()
  replaceUrl(installed)
})
</script>

<template>
  <div class="mx-auto max-w-5xl space-y-5 p-4 sm:p-6">
    <Breadcrumbs :crumbs="crumbs" />
    <h1 class="text-2xl font-semibold">{{ t('dashboard.themes') }}</h1>
    <p v-if="error" role="alert" class="rounded-lg border border-red-500/40 bg-red-500/10 p-3">{{ note(error) }}</p>
    <p v-if="done" role="status" class="rounded-lg border border-emerald-500/40 bg-emerald-500/10 p-3">{{ note(done) }}</p>
    <div v-if="ready" class="grid items-start gap-4 sm:grid-cols-2">
      <section class="space-y-4 rounded-xl border border-border bg-card p-5">
        <h2 class="text-lg font-semibold">{{ t('dashboard.gameFrame') }}</h2>
        <label class="block space-y-1">
          <span class="text-sm">{{ t('dashboard.frameConsole') }}</span>
          <select v-model="selected" :disabled="busy" class="w-full rounded-md border border-border bg-background p-2">
            <option v-for="console_ in consoles" :key="console_.tag" :value="console_.tag">{{ console_.name }}</option>
          </select>
        </label>
        <div class="grid aspect-[4/3] max-h-80 place-items-center overflow-hidden rounded-lg border border-border bg-neutral-900">
          <img v-if="preview || installed" :src="preview || installed" :alt="t('dashboard.framePreview')" class="h-full w-full object-contain" />
          <span v-else-if="!loadingFrame" class="p-3 text-center text-sm text-neutral-300">{{ t('dashboard.originalFrame') }}</span>
        </div>
        <div class="space-y-1">
          <Button size="sm" variant="outline" :disabled="busy" @click="input?.click()">{{ t('dashboard.chooseFrame') }}</Button>
          <input ref="input" type="file" accept="image/png,.png" class="hidden" @change="pick" />
          <p v-if="pending" class="break-all text-sm">{{ pending.name }}</p>
        </div>
        <p class="text-sm text-muted-foreground">{{ t('dashboard.frameLimits') }}</p>
        <div class="flex flex-wrap gap-2">
          <Button :disabled="busy || !pending" @click="applyFrame()">{{ t('dashboard.applyTheme') }}</Button>
          <Button variant="outline" :disabled="busy || loadingFrame" @click="applyFrame(true)">{{ t('dashboard.restoreFrame') }}</Button>
        </div>
      </section>
      <section class="space-y-4 rounded-xl border border-border bg-card p-5">
        <h2 class="text-lg font-semibold">{{ t('dashboard.menuPalette') }}</h2>
        <div class="space-y-2 rounded-lg border border-border p-4" :style="{ backgroundColor: swatch[1] }">
          <p class="text-sm text-neutral-300">{{ t('dashboard.palettePreview') }}</p>
          <p class="rounded border border-white/15 p-2 font-semibold" :style="{ color: swatch[0] }">{{ t('dashboard.paletteSelectedRow') }}</p>
          <p class="px-2 text-sm text-neutral-300">{{ t('dashboard.paletteOtherRow') }}</p>
        </div>
        <fieldset :disabled="busy" class="grid grid-cols-2 gap-2">
          <legend class="sr-only">{{ t('dashboard.menuPalette') }}</legend>
          <label v-for="(colors, key) in palettes" :key="key" class="flex cursor-pointer items-center gap-2 rounded-md border border-border p-2 text-sm">
            <input v-model="palette" type="radio" name="palette" :value="key" />
            <span class="h-3 w-3 shrink-0 rounded-full" :style="{ backgroundColor: colors[0] }"></span>
            {{ t(`dashboard.palette_${key}`) }}
          </label>
        </fieldset>
        <Button :disabled="busy || palette === savedPalette" @click="applyPalette">{{ t('dashboard.applyTheme') }}</Button>
      </section>
    </div>
  </div>
</template>
