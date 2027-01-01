import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Picture, Pictures } from '@/api/pictures'
import PicturesDialog from '@/components/game/PicturesDialog.vue'
import { i18n } from '@/i18n'
import { regionText, sourceText } from '@/lib/pictureOrigin'
import { toastState } from '@/lib/toast'
import { mountPage } from './mountPage'

i18n.global.locale.value = 'en'
const ROUTE = { path: '/', name: 'here', component: { template: '<i />' } }
const MINE: Picture = { id: 'aa-1', source: 'player', region: null }
const THEIRS: Picture = { id: 'bb-2', source: 'launchbox', region: 'us,eu' }

/** A console with one game: what it is asked, and what its sources answer. */
let state: Pictures
let sources: Record<string, [number, unknown]>
let asked: string[]
let refuseUse: [number, unknown] | null

async function answer(url: string, init?: RequestInit): Promise<Response> {
  const { searchParams } = new URL(url, 'http://console')
  const json = ([status, body]: [number, unknown]) => new Response(JSON.stringify(body), { status })
  expect(searchParams.get('rom')).toBe('Alpha.iso')
  if (init?.method !== 'POST') return json([200, state])
  const find = searchParams.get('find')
  asked.push(find ? `find ${find}` : `use ${searchParams.get('use')}`)
  if (find) return json(sources[find]!)
  return json(refuseUse ?? [200, { ok: true }])
}

let page: Awaited<ReturnType<typeof mountPage>>
let events: string[]
beforeEach(async () => {
  state = { current: MINE, previous: [], sources: ['floppy-art', 'launchbox', 'libretro'] }
  sources = {
    'floppy-art': [404, { error: 'no label found' }],
    launchbox: [200, THEIRS],
    libretro: [502, { error: 'art server unavailable' }],
  }
  asked = []
  events = []
  refuseUse = null
  toastState.message = null
  vi.stubGlobal('fetch', vi.fn(answer))
  page = await mountPage(PicturesDialog, [ROUTE], '/', {
    game: { tag: 'PSP', id: 0, rom: 'Alpha.iso' },
    name: 'Alpha',
    onChanged: () => events.push('changed'),
    onClose: () => events.push('close'),
  })
})
afterEach(() => {
  page.close()
  vi.unstubAllGlobals()
  i18n.global.locale.value = 'en'
})

describe('choosing the picture of a game', () => {
  it('asks no source by itself, and one at a time', async () => {
    expect(page.inside().all.current).toEqual(MINE)
    expect(asked).toEqual([])
    await page.act('look', 'launchbox')
    expect(asked).toEqual(['find launchbox'])
    expect(page.inside().found).toEqual({ launchbox: THEIRS })
    expect(events).toEqual([])
  })

  it('tells a source with nothing from one that cannot be reached', async () => {
    await page.act('look', 'floppy-art')
    await page.act('look', 'libretro')
    expect(page.inside().found).toEqual({ 'floppy-art': 'none', libretro: 'failed' })
  })

  it('changes the picture only when one is chosen', async () => {
    await page.act('look', 'launchbox')
    await page.act('take', THEIRS)
    expect(asked).toEqual(['find launchbox', 'use bb-2'])
    expect(events).toEqual(['changed', 'close'])
    expect(toastState.message).toBe('Picture changed')
  })

  it('says why, and stays open, when the old picture cannot be kept', async () => {
    refuseUse = [507, { error: 'not enough space on the card to keep a copy of the file it replaces' }]
    await page.act('take', THEIRS)
    expect(events).toEqual([])
    expect(page.inside().error).toContain('The picture was not changed')
    expect(page.inside().busy).toBe(false)
  })
})

describe('where a picture comes from', () => {
  it('is said in the language of the page', () => {
    expect([sourceText('launchbox'), regionText(THEIRS)]).toEqual(['LaunchBox', 'USA, Europe'])
    i18n.global.locale.value = 'fr'
    expect([sourceText('player'), regionText(THEIRS)]).toEqual(['envoyée depuis cette page', 'États-Unis, Europe'])
  })

  it('is unknown when the console does not say, or says what the page does not know', () => {
    for (const source of [null, '', 'elsewhere']) expect(sourceText(source)).toBe('unknown')
    for (const region of [null, '', 'xx', 'us,xx']) expect(regionText({ region })).toBe('unknown')
  })
})
