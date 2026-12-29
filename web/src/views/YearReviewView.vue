<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { request } from '@/api/client'
import { groupLaunches, type RecordedLaunch } from '@/lib/yearReview'

interface PlayTime {
  platform: string
  seconds: number
}

interface FinishedGame {
  platform: string
  title: string
}

interface YearReview {
  enabled: boolean
  unread?: boolean
  omitted?: number
  games?: RecordedLaunch[]
  annualTime?: (PlayTime & { year: number })[]
  completions?: (FinishedGame & { year: number })[]
  unknownTime?: PlayTime[]
  unknownFinished?: FinishedGame[]
}

const { locale } = useI18n()
const now = new Date()
const year = ref(now.getUTCFullYear())
const review = ref<YearReview | null>(null)
const failed = ref(false)
const grouped = computed(() => groupLaunches(review.value?.games ?? [], now))
const years = computed(() => [...new Set([
  ...grouped.value.years.keys(),
  ...review.value?.annualTime?.map(row => row.year) ?? [],
  ...review.value?.completions?.map(row => row.year) ?? [],
])].sort((a, b) => b - a))
const times = computed(() => review.value?.annualTime?.filter(row => row.year === year.value) ?? [])
const finished = computed(() => review.value?.completions?.filter(row => row.year === year.value) ?? [])

function duration(seconds: number) {
  function unit(value: number, kind: 'hour' | 'minute' | 'second') {
    return new Intl.NumberFormat(locale.value, { style: 'unit', unit: kind, unitDisplay: 'short' }).format(value)
  }
  const hours = Math.floor(seconds / 3600)
  const minutes = Math.floor(seconds / 60) % 60
  return [hours && unit(hours, 'hour'), minutes && unit(minutes, 'minute')].filter(Boolean).join(' ')
    || unit(seconds, 'second')
}
const launches = computed(() => grouped.value.years.get(year.value) ?? [])
const dateFormat = computed(() => new Intl.DateTimeFormat(locale.value, {
  dateStyle: 'medium',
  timeZone: 'UTC',
}))

onMounted(async () => {
  try {
    const response = await request('/api/year-review', undefined, true)
    if (!response.ok) throw new Error('Could not read the play log')
    review.value = await response.json()
  } catch {
    failed.value = true
  }
})
</script>

<template>
  <main class="mx-auto w-full max-w-4xl space-y-6 p-4 sm:p-8">
    <header class="space-y-2">
      <RouterLink :to="{ name: 'dashboard', params: { tab: 'tools' } }" class="inline-flex min-h-11 items-center text-sm text-muted-foreground hover:text-foreground">
        {{ $t('dashboard.tabTools') }}
      </RouterLink>
      <h1 class="text-2xl font-bold sm:text-3xl">{{ $t('tools.yearReview.title') }}</h1>
    </header>

    <p v-if="failed || review?.unread" role="status">{{ $t('tools.yearReview.unread') }}</p>
    <p v-else-if="!review" role="status">{{ $t('common.loading') }}</p>
    <p v-else-if="!review.enabled" role="status">{{ $t('tools.yearReview.disabled') }}</p>
    <template v-else>
      <div class="flex flex-wrap items-center gap-3">
        <label for="review-year" class="font-semibold">{{ $t('tools.yearReview.year') }}</label>
        <select id="review-year" v-model="year" class="min-h-11 rounded-lg border border-border bg-card px-3 text-foreground focus-visible:outline-ring">
          <option v-for="option in years" :key="option" :value="option">{{ option }}</option>
        </select>
      </div>

      <section class="space-y-3 rounded-xl border border-border bg-card p-4 sm:p-5">
        <h2 class="text-lg font-semibold">{{ $t('tools.yearReview.launches') }}</h2>
        <p class="text-sm text-muted-foreground">{{ $t('tools.yearReview.lastOnly') }}</p>
        <p v-if="!launches.length" role="status">{{ $t('tools.yearReview.empty') }}</p>
        <ul v-else class="divide-y divide-border">
          <li v-for="game in launches" :key="JSON.stringify([game.platform, game.title])" class="grid gap-1 py-3 sm:grid-cols-[minmax(0,1fr)_auto] sm:items-center sm:gap-x-5">
            <div class="min-w-0">
              <p class="font-medium break-words">{{ game.title }}</p>
              <p class="text-sm text-muted-foreground">{{ game.platform }}</p>
            </div>
            <time class="text-sm text-muted-foreground" :datetime="new Date(game.at * 1000).toISOString()">
              {{ dateFormat.format(game.at * 1000) }}
            </time>
          </li>
        </ul>
        <p v-if="(review.omitted ?? 0) + grouped.omitted" class="text-sm text-muted-foreground">{{ $t('tools.yearReview.omitted') }}</p>
      </section>

      <section class="space-y-3 rounded-xl border border-border bg-card p-4 sm:p-5">
        <h2 class="text-lg font-semibold">{{ $t('tools.yearReview.playTime') }}</h2>
        <dl v-if="times.length" class="divide-y divide-border">
          <div v-for="row in times" :key="row.platform" class="flex flex-wrap justify-between gap-2 py-2">
            <dt>{{ row.platform }}</dt><dd class="font-medium tabular-nums">{{ duration(row.seconds) }}</dd>
          </div>
        </dl>
        <p v-else>{{ $t('tools.yearReview.noTime') }}</p>
      </section>

      <section class="space-y-3 rounded-xl border border-border bg-card p-4 sm:p-5">
        <h2 class="text-lg font-semibold">{{ $t('tools.yearReview.finished') }}</h2>
        <ul v-if="finished.length" class="divide-y divide-border">
          <li v-for="row in finished" :key="JSON.stringify([row.platform, row.title])" class="grid gap-1 py-2 sm:grid-cols-[minmax(0,1fr)_auto] sm:items-center">
            <span class="font-medium break-words">{{ row.title }}</span>
            <span class="text-sm text-muted-foreground">{{ row.platform }}</span>
          </li>
        </ul>
        <p v-else>{{ $t('tools.yearReview.noFinish') }}</p>
      </section>

      <section v-if="review.unknownTime?.length || review.unknownFinished?.length" class="space-y-3 rounded-xl border border-border bg-card p-4 sm:p-5">
        <h2 class="text-lg font-semibold">{{ $t('tools.yearReview.unknown') }}</h2>
        <p class="text-sm text-muted-foreground">{{ $t('tools.yearReview.unknownNote') }}</p>
        <dl v-if="review.unknownTime?.length" class="divide-y divide-border">
          <div v-for="row in review.unknownTime" :key="row.platform" class="flex flex-wrap justify-between gap-2 py-2">
            <dt>{{ row.platform }}</dt><dd class="font-medium tabular-nums">{{ duration(row.seconds) }}</dd>
          </div>
        </dl>
        <ul v-if="review.unknownFinished?.length" class="divide-y divide-border">
          <li v-for="row in review.unknownFinished" :key="JSON.stringify([row.platform, row.title])" class="grid gap-1 py-2 sm:grid-cols-[minmax(0,1fr)_auto] sm:items-center">
            <span class="font-medium break-words">{{ row.title }}</span>
            <span class="text-sm text-muted-foreground">{{ row.platform }}</span>
          </li>
        </ul>
      </section>
    </template>
  </main>
</template>
