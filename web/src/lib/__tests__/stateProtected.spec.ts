import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import StatesTab from '@/components/game/StatesTab.vue'
import { i18n } from '@/i18n'
import { groupStates } from '@/lib/states'
import { mountPage } from './mountPage'

vi.mock('@/lib/confirm', () => ({ confirm: async () => true }))

const routes = [{ path: '/platform/:tag/game/:id/:tab?', name: 'game', component: { template: '<i />' } }]
const cores = (marked: boolean) => [{
  id: 'mgba', core: 'mGBA', resume: false, states: [{ stamp: '2026-10-01_10-00-00', size: 1, protected: marked }],
}]
const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status })

let marked: boolean
let refusal: Response
let page: Awaited<ReturnType<typeof mountPage>>
const onChanged = vi.fn()
const states = () => page.inside().cores.flatMap((c: ReturnType<typeof cores>[0]) => c.states)
const why = () => page.inside().rowError.get('mgba/2026-10-01_10-00-00')

beforeEach(async () => {
  marked = false
  onChanged.mockClear()
  vi.stubGlobal('localStorage', { setItem: () => {}, removeItem: () => {}, getItem: () => null })
  vi.stubGlobal('fetch', vi.fn(async (url: string, init?: RequestInit) => {
    if (init?.method === 'DELETE') return refusal
    return url.includes('/thumb') ? json(404, {}) : json(200, { cores: cores(marked) })
  }))
  page = await mountPage(StatesTab, routes, '/platform/GBA/game/2/states',
    { game: { tag: 'GBA', id: 2, rom: 'Zelda.gba' }, version: 0, onChanged })
})
afterEach(() => {
  page.close()
  vi.unstubAllGlobals()
})

describe('a protected state', () => {
  it('is known as such by the page', () => {
    expect(groupStates(cores(true))[0]!.states[0]!.protected).toBe(true)
  })

  it.each([
    ['en', 'Delete failed: this state is protected, remove the protection on the console first'],
    ['fr', 'Échec de la suppression : cet état est protégé, retirez d\'abord la protection sur la console'],
  ] as const)('protected since the list was read: it stays, now marked, and the page says why, in %s', async (lang, said) => {
    i18n.global.locale.value = lang
    marked = true
    refusal = json(409, { error: 'the state is protected' })
    await page.act('onDelete', 'mgba', '2026-10-01_10-00-00')
    expect(states().map((s: { protected: boolean }) => s.protected)).toEqual([true])
    expect(why().replace(/\s/g, ' ')).toBe(said)
    expect(onChanged).not.toHaveBeenCalled()
  })

  it('a delete the console could not do says no more than that', async () => {
    i18n.global.locale.value = 'en'
    refusal = json(500, { error: 'delete failed' })
    await page.act('onDelete', 'mgba', '2026-10-01_10-00-00')
    expect(states()).toHaveLength(1)
    expect(why()).toBe('Delete failed')
  })
})
