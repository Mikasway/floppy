<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { getGames, request, type GameRef, type GameRow } from '@/api/client'
import { listCollections } from '@/api/collections'

interface Platform {
  tag: string
  name: string
}

interface SelectedGame extends GameRef {
  name: string
}

interface Result {
  updated: number[]
  failed: { index: number; code: string }[]
}

const platforms = ref<Platform[]>([])
const current = ref('')
const games = ref<GameRow[]>([])
const collections = ref<string[]>([])
const selected = ref(new Map<string, SelectedGame>())
const limit = ref(0)
const search = ref('')
const listRefresh = ref(0)
const action = ref('favorite')
const status = ref('playing')
const collection = ref('')
const loading = ref(true)
const listFailed = ref(false)
const busy = ref(false)
const updated = ref<number | null>(null)
const failed = ref<{ name: string; code: string }[]>([])
const writeFailed = ref(false)
let listRequest = 0

const filtered = computed(() => {
  const match = search.value.trim().toLocaleLowerCase()
  return games.value.filter(game => game.displayName.toLocaleLowerCase().includes(match))
})
const key = (tag: string, id: number, rom: string) => JSON.stringify([tag, id, rom])

function toggle(game: GameRow) {
  const tag = current.value
  const identity = key(tag, game.id, game.rom)
  if (selected.value.delete(identity)) return
  if (selected.value.size < limit.value) {
    selected.value.set(identity, { tag, id: game.id, rom: game.rom, name: game.displayName })
  }
}

onMounted(async () => {
  try {
    const response = await request('/api/game-batch', undefined, true)
    if (!response.ok) throw new Error('Could not read the library')
    const data = await response.json()
    platforms.value = data.platforms
    limit.value = data.maxGames
    current.value = platforms.value[0]?.tag ?? ''
    if (!current.value) loading.value = false
  } catch {
    loading.value = false
    listFailed.value = true
  }
  try {
    collections.value = (await listCollections()).map(item => item.name)
    collection.value = collections.value[0] ?? ''
  } catch {
    collections.value = []
  }
})

watch([current, listRefresh], async ([tag]) => {
  const sequence = ++listRequest
  games.value = []
  loading.value = true
  listFailed.value = false
  try {
    const data = await getGames(tag)
    if (sequence === listRequest) games.value = data.games
  } catch {
    if (sequence === listRequest) listFailed.value = true
  } finally {
    if (sequence === listRequest) loading.value = false
  }
})

async function apply() {
  const batch = [...selected.value.entries()]
  if (busy.value || !batch.length) return
  busy.value = true
  updated.value = null
  failed.value = []
  writeFailed.value = false
  try {
    const response = await request('/api/game-batch', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        action: action.value,
        status: status.value,
        collection: collection.value,
        games: batch.map(([, { tag, id, rom }]) => ({ tag, id, rom })),
      }),
    }, true)
    if (!response.ok) throw new Error('Could not update games')
    const result: Result = await response.json()
    updated.value = result.updated.length
    for (const index of result.updated) {
      const row = batch[index]
      if (row) selected.value.delete(row[0])
    }
    failed.value = result.failed.flatMap(({ index, code }) => {
      const row = batch[index]
      if (!row) return []
      if (code === 'staleGame' || code === 'invalidGame' || code === 'duplicateGame') {
        selected.value.delete(row[0])
      }
      return [{ name: row[1].name, code }]
    })
    if (result.failed.some(failure => failure.code === 'staleGame')) listRefresh.value++
  } catch {
    writeFailed.value = true
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <main class="mx-auto w-full max-w-4xl space-y-5 p-4 sm:p-8">
    <RouterLink :to="{ name: 'dashboard', params: { tab: 'tools' } }" class="inline-flex min-h-11 items-center text-sm text-muted-foreground hover:text-foreground">
      {{ $t('dashboard.tabTools') }}
    </RouterLink>
    <h1 class="text-2xl font-bold sm:text-3xl">{{ $t('tools.batchGames.title') }}</h1>

    <form class="space-y-4 rounded-xl border border-border bg-card p-4" @submit.prevent="apply">
      <fieldset :disabled="busy" class="grid gap-3 sm:grid-cols-2">
        <label class="grid gap-1">
          <span>{{ $t('tools.batchGames.action') }}</span>
          <select v-model="action" class="min-h-11 rounded-lg border border-border bg-background px-2">
            <option value="favorite">{{ $t('tools.batchGames.favorite') }}</option>
            <option value="status">{{ $t('tools.batchGames.status') }}</option>
            <option v-if="collections.length" value="collection">{{ $t('tools.batchGames.collection') }}</option>
          </select>
        </label>
        <label v-if="action === 'status'" class="grid gap-1">
          <span>{{ $t('tools.batchGames.status') }}</span>
          <select v-model="status" class="min-h-11 rounded-lg border border-border bg-background px-2">
            <option value="try">{{ $t('tools.batchGames.try') }}</option>
            <option value="playing">{{ $t('tools.batchGames.playing') }}</option>
            <option value="hold">{{ $t('tools.batchGames.hold') }}</option>
            <option value="none">{{ $t('tools.batchGames.none') }}</option>
          </select>
        </label>
        <label v-if="action === 'collection'" class="grid gap-1">
          <span>{{ $t('tools.batchGames.chooseCollection') }}</span>
          <select v-model="collection" class="min-h-11 rounded-lg border border-border bg-background px-2">
            <option v-for="name in collections" :key="name" :value="name">{{ name }}</option>
          </select>
        </label>
      </fieldset>
      <div class="flex flex-wrap items-center gap-3">
        <button type="submit" :disabled="busy || !selected.size" class="min-h-11 rounded-lg bg-primary px-4 font-semibold text-primary-foreground disabled:opacity-40">
          {{ $t('tools.batchGames.apply') }}
        </button>
        <button v-if="selected.size" type="button" :disabled="busy" class="min-h-11 px-2 text-sm underline" @click="selected.clear()">
          {{ $t('tools.batchGames.clear') }}
        </button>
        <p role="status" class="text-sm text-muted-foreground">{{ $t('tools.batchGames.selected', { count: selected.size, limit }) }}</p>
      </div>
      <div v-if="writeFailed || updated !== null" role="status">
        <p v-if="writeFailed">{{ $t('tools.batchGames.writeFailed') }}</p>
        <p v-else>{{ $t('tools.batchGames.updated', { count: updated }) }}</p>
        <ul v-if="failed.length" class="mt-2 list-disc space-y-1 pl-5 text-sm">
          <li v-for="(failure, index) in failed" :key="index">
            {{ failure.name }} — {{ $t('tools.batchGames.' + failure.code) }}
          </li>
        </ul>
      </div>
    </form>

    <div v-if="platforms.length" class="grid gap-3 sm:grid-cols-2">
      <label class="grid gap-1">
        <span>{{ $t('tools.batchGames.platform') }}</span>
        <select v-model="current" class="min-h-11 rounded-lg border border-border bg-card px-2">
          <option v-for="platform in platforms" :key="platform.tag" :value="platform.tag">{{ platform.name }}</option>
        </select>
      </label>
      <label class="grid gap-1">
        <span>{{ $t('tools.batchGames.search') }}</span>
        <input v-model="search" type="search" class="min-h-11 rounded-lg border border-border bg-card px-2">
      </label>
    </div>

    <p v-if="loading" role="status">{{ $t('common.loading') }}</p>
    <p v-else-if="listFailed" role="status">{{ $t('tools.batchGames.listFailed') }}</p>
    <p v-else-if="!filtered.length" role="status">{{ $t('tools.batchGames.empty') }}</p>
    <ul v-else class="divide-y divide-border rounded-xl border border-border bg-card">
      <li v-for="game in filtered" :key="key(current, game.id, game.rom)">
        <label class="flex min-h-11 cursor-pointer items-center gap-3 px-4 py-2">
          <input
            type="checkbox"
            class="h-5 w-5 shrink-0"
            :checked="selected.has(key(current, game.id, game.rom))"
            :disabled="busy || (selected.size >= limit && !selected.has(key(current, game.id, game.rom)))"
            @change="toggle(game)"
          >
          <span class="min-w-0 break-words">{{ game.displayName }}</span>
        </label>
      </li>
    </ul>
  </main>
</template>
