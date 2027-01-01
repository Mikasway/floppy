<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { fetchGameArt, deleteGameArt, deleteGame, getGame, getGames, renameGame, cartPath, refusalOf, StaleListError, type GameDetail, type GameRef } from '@/api/client'
import { uploadGameArt } from '@/api/gameUpload'
import { platformName, platformRoute } from '@/api/platforms'
import { cartAspect } from '@/lib/coverMode'
import { useCartImage } from '@/composables/useCartImage'
import { confirm } from '@/lib/confirm'
import { fileStem } from '@/lib/names'
import { renamedGame } from '@/lib/renamedGame'
import { uploadErrorText } from '@/lib/uploadError'
import ErrorNote from '@/components/ui/ErrorNote.vue'
import { renamedFrom } from '@/lib/staleGame'
import { toast, toastState } from '@/lib/toast'
import Button from '@/components/ui/Button.vue'
import Modal from '@/components/ui/Modal.vue'
import Dropdown from '@/components/ui/Dropdown.vue'
import type { DropdownItem } from '@/components/ui/Dropdown.vue'
import RenameDialog from '@/components/file/RenameDialog.vue'
import Breadcrumbs, { type Crumb } from '@/components/layout/Breadcrumbs.vue'
import { ImagePlus, ImageOff, Trash2, Pencil, CloudDownload } from 'lucide-vue-next'
import GameAbout from '@/components/game/GameAbout.vue'
import GamePicture from '@/components/game/GamePicture.vue'
import RomTab from '@/components/game/RomTab.vue'
import SavesTab from '@/components/game/SavesTab.vue'
import StatesTab from '@/components/game/StatesTab.vue'
import GuidesTab from '@/components/game/GuidesTab.vue'

type TabKey = 'rom' | 'saves' | 'states' | 'guides'
const TAB_KEYS: readonly TabKey[] = ['rom', 'saves', 'states', 'guides']

const props = defineProps<{ tag: string; id: string; tab?: string }>()
const router = useRouter()
const route = useRoute()
const { t } = useI18n()

const game = ref<GameDetail | null>(null)
/** What every ask is about: the game shown, never whichever is now at the place in the address. */
const shown = computed<GameRef>(() => ({ tag: props.tag, id: game.value!.id, rom: game.value!.rom }))

function backRoute() {
  const query = route.query.page ? { page: route.query.page } : {}
  return platformRoute(props.tag, query)
}

const crumbs = computed<Crumb[]>(() => {
  const query = route.query.page ? { page: route.query.page } : {}
  return [
    { label: t('platform.crumbPlatforms'), to: { name: 'dashboard' } },
    { label: platformName(props.tag), to: platformRoute(props.tag, query) },
    { label: game.value?.displayName ?? '' },
  ]
})
const loading = ref(true)
const error = ref<string | null>(null)
const uploadError = ref('')
const hero = ref<HTMLElement | null>(null)
const cartSrc = useCartImage(() => game.value ? cartPath(game.value) : undefined, hero)
const showDelete = ref(false)
const purge = ref(false)
const deleting = ref(false)
const showRename = ref(false)
const fetching = ref(false)

const activeTab = computed<TabKey>(() =>
  TAB_KEYS.includes(props.tab as TabKey) ? (props.tab as TabKey) : 'rom',
)

function selectTab(tab: TabKey) {
  router.replace(`/platform/${encodeURIComponent(props.tag)}/game/${props.id}/${tab}`)
}

watch(() => props.tab, t => {
  uploadError.value = ''
  if (t && !TAB_KEYS.includes(t as TabKey)) selectTab('rom')
}, { immediate: true })

const tabs = computed(() => {
  const g = game.value
  return [
    { key: 'rom' as TabKey, label: t('game.tabGameFiles'), count: null as number | null },
    { key: 'saves' as TabKey, label: t('game.tabSaves'), count: g?.savesCount ?? 0 },
    { key: 'states' as TabKey, label: t('game.tabSaveStates'), count: g?.statesCount ?? 0 },
    { key: 'guides' as TabKey, label: t('game.tabGuides'), count: g?.guidesCount ?? 0 },
  ]
})

let lastLoad = 0

/** The game the page is for, as soon as its file name is known: asked again after a failure. */
let expected: string | undefined

async function loadGame() {
  const mine = ++lastLoad
  loading.value = true
  error.value = null
  try {
    const read = await getGame(props.tag, Number(props.id), expected)
    // Another game was opened meanwhile.
    if (mine !== lastLoad) return
    expected = read.rom
    game.value = read
  } catch {
    if (mine === lastLoad) error.value = t('game.loadFailed')
  } finally {
    if (mine === lastLoad) loading.value = false
  }
}

/** Has the tabs read their files again: what one changes shows in the others. */
const version = ref(0)

/** A tab changed the game: what was said of a label no longer stands. */
function onChanged() {
  version.value++
  uploadError.value = ''
  return reloadRow()
}

async function reloadRow() {
  // A rename opened the new place of the game: it is being read already.
  if (!game.value) return
  const asked = shown.value
  const read = await getGame(asked.tag, asked.id, asked.rom)
  // Another game was opened meanwhile.
  if (game.value?.rom === asked.rom) game.value = read
}

const labelInput = ref<HTMLInputElement | null>(null)

async function onLabelPicked(event: Event) {
  const el = event.target as HTMLInputElement
  const file = el.files?.[0]
  el.value = ''
  if (!file) return
  uploadError.value = ''
  try {
    await uploadGameArt(shown.value, file)
    await reloadRow()
  } catch (e) {
    uploadError.value = uploadErrorText(e, t('game.artUploadFailed'))
  }
}

async function onFetchArt() {
  if (fetching.value) return
  if (game.value?.hasArt && !await confirm({ title: t('game.fetchReplaceTitle'), confirmLabel: t('game.fetchReplace') })) return
  fetching.value = true
  uploadError.value = ''
  toast(t('game.fetchingLabel'), true)
  try {
    const found = await fetchGameArt(shown.value)
    toast(found ? t('game.fetchedLabel') : t('game.fetchNoLabel'))
  } catch (e) {
    // The list is then shown, with its own message.
    if (!(e instanceof StaleListError) || toastState.working) toast(t('game.fetchFailed'))
    return
  } finally {
    fetching.value = false
  }
  // The search is over, whatever comes of reading the game again.
  await reloadRow().catch((e: unknown) => {
    if (!(e instanceof StaleListError)) uploadError.value = t('game.loadFailed')
  })
}

async function onDeleteArt() {
  if (!await confirm({ title: t('game.deleteBoxArtTitle'), confirmLabel: t('common.delete'), destructive: true })) return
  uploadError.value = ''
  try {
    await deleteGameArt(shown.value)
    await reloadRow()
  } catch {
    error.value = t('game.artDeleteFailed')
  }
}

async function confirmDelete() {
  deleting.value = true
  try {
    await deleteGame(shown.value, purge.value)
    router.push(backRoute())
  } catch {
    error.value = t('game.deleteGameFailed')
    deleting.value = false
    showDelete.value = false
  }
}

const actionItems = computed<DropdownItem[]>(() => {
  const items: DropdownItem[] = [
    { label: t('common.rename'), icon: Pencil, onSelect: () => { showRename.value = true } },
  ]
  items.push(
    { label: t('game.fetchLabel'), icon: CloudDownload, onSelect: onFetchArt },
    { label: t('game.customLabel'), icon: ImagePlus, onSelect: () => labelInput.value?.click() },
  )
  if (game.value?.hasArt) {
    items.push({ label: t('game.removeArt'), icon: ImageOff, danger: true, onSelect: onDeleteArt })
  }
  items.push({ label: t('common.delete'), icon: Trash2, danger: true, onSelect: () => { purge.value = false; showDelete.value = true } })
  return items
})

async function onRenameGame(newName: string) {
  uploadError.value = ''
  try {
    const from = shown.value
    renamedFrom(from)
    try {
      await renameGame(from, newName)
    } catch (e) {
      renamedFrom(undefined)
      throw e
    }
    await followRenamed(newName)
  } catch (e) {
    if (e instanceof StaleListError && !left) {
      toast(t('game.staleList'))
      router.push(backRoute())
      return
    }
    // The login page is shown, with why.
    if (refusalOf(e)) return
    uploadError.value = uploadErrorText(e, t('game.renameGameFailed'))
  } finally {
    showRename.value = false
  }
}

let left = false
onBeforeUnmount(() => { left = true })

/** Its new name may have moved it in the list. Back to the list rather than show another game. */
async function followRenamed(newName: string) {
  const from = shown.value
  const list = await getGames(from.tag).catch((e: unknown) => {
    if (refusalOf(e)) throw e
    return null
  })
  if (left || game.value?.rom !== from.rom) return
  const found = renamedGame(list?.games ?? [], from.rom, newName)
  if (!found) {
    toast(t('game.renamedInList'))
    await router.push(backRoute())
  } else if (found.id === from.id) {
    if (found.rom === from.rom) renamedFrom(undefined)
    expected = found.rom
    await loadGame()
  } else {
    following = found.rom
    await router.replace({ name: 'game', params: { ...route.params, id: found.id }, query: route.query })
  }
}

/** The game the next address is for, when the page itself changes it. */
let following: string | undefined

watch(() => [props.tag, props.id], () => {
  expected = following
  following = undefined
  game.value = null
  loadGame()
})
onMounted(() => {
  renamedFrom(undefined)
  loadGame()
})
</script>

<template>
  <div class="mx-auto max-w-[1600px] p-6">
    <input ref="labelInput" type="file" class="hidden" @change="onLabelPicked" />
    <p v-if="loading" class="text-base text-foreground/75 py-8 text-center">{{ $t('common.loading') }}</p>
    <div v-else-if="error" class="text-base py-8 text-center space-y-2">
      <p class="text-destructive">{{ error }}</p>
      <Button variant="outline" size="sm" @click="loadGame">{{ $t('common.retry') }}</Button>
    </div>
    <template v-else-if="game">
      <div class="flex items-center justify-between gap-3 mb-4">
        <Breadcrumbs :items="crumbs" />
        <Dropdown class="shrink-0" :items="actionItems" />
      </div>

      <ErrorNote v-if="uploadError" class="mb-4">{{ uploadError }}</ErrorNote>

      <div ref="hero" class="relative rounded-xl overflow-hidden bg-card">
        <template v-if="cartSrc">
          <img
            :src="cartSrc"
            aria-hidden="true"
            class="absolute inset-0 h-full w-full object-cover"
            style="filter: blur(28px) brightness(0.5); transform: scale(1.25)"
          />
          <div class="absolute inset-0 bg-black/40"></div>
        </template>
        <div class="relative p-5">
          <div class="flex flex-col sm:flex-row sm:items-end gap-5">
            <div class="shrink-0 h-32 max-w-full" :style="{ aspectRatio: String(cartAspect(props.tag)) }">
              <img
                v-if="cartSrc"
                :src="cartSrc"
                :alt="game.displayName"
                loading="lazy"
                decoding="async"
                class="h-full w-full object-contain drop-shadow-xl"
              />
            </div>
            <div class="min-w-0 pb-1">
              <h1 class="text-2xl sm:text-3xl font-extrabold tracking-tight text-white break-words">{{ game.displayName }}</h1>
              <div class="text-sm text-white/75 mt-1.5">{{ game.platformDisplayName }}</div>
            </div>
          </div>
        </div>
      </div>

      <GamePicture :key="`${tag}/${game.rom}`" :game="shown" :name="game.displayName" :picture="game.cartUrl" @changed="onChanged" />

      <GameAbout v-if="game.hasAbout" :key="`${tag}/${game.rom}`" :game="shown" :name="game.displayName" @changed="onChanged" />

      <div class="flex items-center gap-1 border-b border-border mt-6">
        <button
          v-for="t in tabs"
          :key="t.key"
          class="slot-label hidden sm:inline-flex items-center first:pl-0 px-3 py-1.5 text-xs transition-colors border-b-2 -mb-px whitespace-nowrap"
          :class="activeTab === t.key ? 'border-accent text-foreground' : 'border-transparent text-muted-foreground hover:text-foreground'"
          :aria-current="activeTab === t.key ? 'page' : undefined"
          @click="selectTab(t.key)"
        >
          {{ t.label }}<span v-if="t.count !== null"> ({{ t.count }})</span>
        </button>
        <select
          class="sm:hidden flex-1 my-2 rounded-lg border border-border bg-card px-3 py-2 text-base font-medium"
          :value="activeTab"
          @change="selectTab(($event.target as HTMLSelectElement).value as TabKey)"
        >
          <option v-for="t in tabs" :key="t.key" :value="t.key">
            {{ t.label }}{{ t.count !== null ? ` (${t.count})` : '' }}
          </option>
        </select>
        <div id="game-tab-actions" class="ml-auto flex items-center gap-2 shrink-0"></div>
      </div>

      <div class="mt-6">
        <keep-alive>
          <RomTab v-if="activeTab === 'rom'" :game="shown" />
          <SavesTab v-else-if="activeTab === 'saves'" :game="shown" :version="version" @changed="onChanged" />
          <StatesTab v-else-if="activeTab === 'states'" :game="shown" :version="version" @changed="onChanged" />
          <GuidesTab v-else-if="activeTab === 'guides'" :game="shown" @changed="onChanged" />
                  </keep-alive>
      </div>

      <RenameDialog
        v-if="showRename && game"
        :current-name="fileStem(game.rom)"
        @close="showRename = false"
        @rename="onRenameGame"
      />

      <Modal v-if="showDelete" :title="$t('game.deleteGameTitle')" @close="deleting || (showDelete = false)">
        <p class="text-sm text-foreground/70">
          {{ $t('game.deleteGameBody', { name: game.displayName }) }}
        </p>
        <label class="flex items-center gap-2.5 text-sm text-foreground/85 cursor-pointer">
          <input type="checkbox" v-model="purge" :disabled="deleting" class="h-4 w-4 accent-destructive" />
          {{ $t('game.deleteGamePurgeLabel') }}
        </label>
        <template #footer>
          <Button variant="ghost" :disabled="deleting" @click="showDelete = false">{{ $t('common.cancel') }}</Button>
          <Button variant="destructive" :disabled="deleting" @click="confirmDelete">
            {{ deleting ? $t('game.deleting') : $t('common.delete') }}
          </Button>
        </template>
      </Modal>
    </template>
  </div>
</template>
