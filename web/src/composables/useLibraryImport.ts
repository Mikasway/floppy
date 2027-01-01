import { computed, onBeforeUnmount, reactive, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { refusalOf } from '@/api/client'
import { libraryGames } from '@/api/library'
import { useTurn } from '@/composables/useBagTrip'
import { shelvesOf } from '@/lib/library/folders'
import type { Mine } from '@/lib/library/match'
import { makePlan, type Gift, type Plan } from '@/lib/library/plan'
import { readFolder } from '@/lib/library/read'
import { emptyTally, sendGifts, type Halt, type Tally } from '@/lib/library/send'
import { fileStem } from '@/lib/names'
import { toast } from '@/lib/toast'

/** The way of a library to the console: read here, looked at, then sent game by game. */
export function useLibraryImport() {
  const { t } = useI18n()
  const step = ref<'idle' | 'reading' | 'preview' | 'sending' | 'done' | 'stopped'>('idle')
  const error = ref('')
  const plan = shallowRef<Plan>()
  const total = ref(0)
  const tally = reactive<Tally>(emptyTally())
  const halt = ref<Halt | null>(null)
  const stopping = ref(false)
  let away = false

  const mine = computed(() => step.value !== 'idle')
  const others = useTurn(() => mine.value)
  const busy = computed(() => mine.value || others.value)

  function failed(text: string) {
    step.value = 'idle'
    error.value = text
  }

  async function take(chosen: File[]) {
    if (busy.value) return
    step.value = 'reading'
    error.value = ''
    const files = new Map(chosen.map((file) => [file.webkitRelativePath, file]))
    try {
      const { offers, leftLists } = await readFolder(files)
      if (!offers.length) return failed(leftLists ? t('tools.library.leftLists', leftLists) : t('tools.library.none'))
      const games: Mine[] = []
      const names = new Map<string, string>()
      for (const tag of new Set(offers.flatMap(({ dir }) => shelvesOf(dir)))) {
        if (away) return
        const list = await libraryGames(tag).catch((e: unknown) => { throw refusalOf(e) ? e : new Error('console') })
        if (!list) continue
        names.set(tag, list.displayName)
        for (const { id, rom, hasArt, hasAbout } of list.games) games.push({ tag, id, rom, name: fileStem(rom), hasArt, hasAbout })
      }
      const made = await makePlan(offers, games, names, files, leftLists)
      // The page was left while the folder was read: nothing is asked behind the user's back.
      if (away) return
      plan.value = made
      step.value = 'preview'
    } catch (e) {
      // The PIN was refused: the login page says so.
      if (refusalOf(e)) step.value = 'idle'
      else failed(t(e instanceof Error && e.message === 'console' ? 'tools.library.lost' : 'tools.library.unread'))
    }
  }

  async function send(gifts: Gift[]) {
    if (step.value !== 'preview') return
    Object.assign(tally, emptyTally())
    total.value = gifts.length
    halt.value = null
    stopping.value = false
    step.value = 'sending'
    try {
      halt.value = await sendGifts(gifts, tally, () => stopping.value)
    } catch (e) {
      if (refusalOf(e)) {
        step.value = 'idle'
        return
      }
      halt.value = 'lost'
    }
    step.value = tally.games === total.value ? 'done' : 'stopped'
    // Another page is on screen: what became of it is said there.
    if (away && step.value === 'stopped') toast(t(`tools.library.${halt.value ? 'part' : 'stopped'}Title`))
  }

  function stop() {
    stopping.value = true
  }

  function close() {
    step.value = 'idle'
    plan.value = undefined
  }

  onBeforeUnmount(() => {
    away = true
    stop()
  })

  return { step, error, plan, total, tally, halt, stopping, busy, take, send, stop, close }
}
