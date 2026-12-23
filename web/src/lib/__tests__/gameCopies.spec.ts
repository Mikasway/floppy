import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import * as client from '@/api/client'
import type { GameCopy } from '@/api/client'
import GameCopies from '@/components/game/GameCopies.vue'
import SavesTab from '@/components/game/SavesTab.vue'
import StatesTab from '@/components/game/StatesTab.vue'
import { i18n } from '@/i18n'
import { copyDate, copyDetails, copyQuestion } from '@/lib/copies'
import { leaveStaleGame } from '@/lib/staleGame'
import { toastState } from '@/lib/toast'
import { mountPage, settled } from './mountPage'

let agreed: boolean
const asked: { title: string; body?: string }[] = []
vi.mock('@/lib/confirm', () => ({ confirm: async (o: { title: string }) => { asked.push(o); return agreed } }))

const nowhere = { template: '<i />' }
const routes = [
  { path: '/platform/:tag/game/:id/:tab?', name: 'game', component: nowhere },
  { path: '/platform/:tag', name: 'platform', component: nowhere },
]
const copy = (id: string, more: Partial<GameCopy> = {}): GameCopy =>
  ({ id, kind: 'save', origin: 'web', file: 'Zelda.sav', time: 1_790_000_000, size: 131072, ...more })
const SAVE = copy('web/2026-09-21/Saves/GBA/Zelda & co.sav')
const STATE = copy('restore/x', { kind: 'state', origin: 'restore', file: 'resume.state', core: 'mGBA', stamp: 'resume' })

let list: { copies: GameCopy[]; complete: boolean }
let reply: { status: number; body: unknown }
let calls: { method: string; what: string; id: string | null; rom: string | null }[]
let page: Awaited<ReturnType<typeof mountPage>>
const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status })

async function open(kind: GameCopy['kind'] = 'save') {
  page = await mountPage(GameCopies, routes, '/platform/GBA/game/2/saves', { game: { tag: 'GBA', id: 2, rom: 'Zelda & co.gba' }, kind })
  client.setStaleListHandler(leaveStaleGame(page.router))
}
const shown = () => (page.inside().copies as GameCopy[]).map((c) => c.id)

beforeEach(() => {
  i18n.global.locale.value = 'en'
  agreed = true
  asked.length = 0
  calls = []
  list = { copies: [SAVE, STATE], complete: true }
  reply = { status: 200, body: { ok: true, changed: true, resumeCores: [] } }
  toastState.message = null
  vi.stubGlobal('localStorage', { setItem: () => {}, removeItem: () => {}, getItem: () => null })
  vi.stubGlobal('fetch', vi.fn(async (url: string, init?: RequestInit) => {
    const { pathname, searchParams } = new URL(url, 'http://console')
    const method = init?.method ?? 'GET'
    calls.push({ method, what: pathname, id: searchParams.get('id'), rom: searchParams.get('rom') })
    return method === 'GET' ? json(200, list) : json(reply.status, reply.body)
  }))
})
afterEach(() => {
  page.close()
  vi.unstubAllGlobals()
})

describe('the copies of a game', () => {
  it('are shown where what they are of is: saves with the saves, states with the states', async () => {
    await open()
    expect(shown()).toEqual([SAVE.id])
    page.close()
    await open('state')
    expect(shown()).toEqual([STATE.id])
  })

  it('are given back by their id, with the file of the game', async () => {
    await open()
    await page.act('giveBack', SAVE)
    expect(calls.map((c) => c.method)).toEqual(['GET', 'POST'])
    expect(calls[1]).toEqual({ method: 'POST', what: '/api/games/GBA/2/copies', id: SAVE.id, rom: 'Zelda & co.gba' })
    expect(toastState.message).toBe('Save restored.')
  })

  it('are given back only once the user knows the current save is kept, and agrees', async () => {
    agreed = false
    await open()
    await page.act('giveBack', SAVE)
    expect(asked[0]!.body).toContain('Copies of the current save and of the resume state, if any, are kept first.')
    expect(calls.map((c) => c.method)).toEqual(['GET'])
  })

  it.each([
    [{ changed: false, resumeCores: [] }, 'The game already has this copy, nothing changed.'],
    [{ changed: true, resumeCores: ['mGBA'] }, 'Save restored: the game will start with it. A copy of its resume state is kept in "Save States".'],
  ])('says what became of the game: %o', async (body, said) => {
    reply = { status: 200, body }
    await open()
    await page.act('giveBack', SAVE)
    expect(toastState.message).toBe(said)
  })

  it.each([
    [409, 'the game is running', 'this game is open on the console, quit it and try again'],
    [404, 'copy not found', 'this copy is no longer on the card'],
    [413, 'the file on the card is too big to be copied first, nothing was replaced', 'the current file is too big to keep a copy of it first, nothing was replaced'],
    [413, 'the card cannot store a file this big', 'this file is too big for the card'],
    [500, 'the card is read-only', 'the card is read-only'],
    [507, 'not enough space on the card', 'there is not enough space on the card'],
    [507, 'not enough space on the card to keep a copy of the file it replaces', 'there is not enough space on the card to keep a copy of the current file first'],
  ])('a refusal %i "%s" is told, and the page stays', async (status, error, why) => {
    reply = { status, body: { error } }
    await open()
    await page.act('giveBack', SAVE)
    expect(page.inside().error).toContain(why)
    expect(page.at()).toBe('/platform/GBA/game/2/saves')
    expect(toastState.message).toBeNull()
  })

  it('goes back to the list when another game took the place', async () => {
    reply = { status: 409, body: { error: 'the game at that id has changed' } }
    await open()
    await page.act('giveBack', SAVE)
    expect(page.at()).toBe('/platform/GBA')
    expect(toastState.message).toBe(i18n.global.t('game.staleList'))
  })

  it('keeps those it has when they cannot be read again, and says so', async () => {
    await open()
    vi.stubGlobal('fetch', vi.fn(async () => json(503, { error: 'busy' })))
    await page.act('load')
    expect(shown()).toEqual([SAVE.id])
    expect(page.inside().loadError).toContain('the console is busy')
  })
})

describe('what is read again', () => {
  it('the copies, each time the game changed', async () => {
    await open()
    list = { copies: [copy('new'), SAVE], complete: true }
    page.props.version = 1
    await settled()
    expect(shown()).toEqual(['new', SAVE.id])
  })

  it('the saves and the page of the game, when a copy was given back', async () => {
    const onChanged = vi.fn()
    page = await mountPage(SavesTab, routes, '/platform/GBA/game/2/saves', { game: { tag: 'GBA', id: 2, rom: 'Zelda.gba' }, onChanged })
    calls = []
    await page.act('onGivenBack')
    expect(calls.map((c) => c.what)).toEqual(['/api/games/GBA/2/saves'])
    expect(onChanged).toHaveBeenCalledTimes(1)
  })

  it('the saves, which stay on screen meanwhile and when they cannot be read', async () => {
    const game = { tag: 'GBA', id: 2, rom: 'Zelda.gba' }
    vi.stubGlobal('fetch', vi.fn(async () => json(200, { files: [{ name: 'Zelda.sav', size: 1, modified: 0 }] })))
    page = await mountPage(SavesTab, routes, '/platform/GBA/game/2/saves', { game })
    let answer = () => {}
    vi.stubGlobal('fetch', vi.fn(() => new Promise((r) => { answer = () => r(json(503, { error: 'busy' })) })))
    const done = page.act('onGivenBack')
    await settled()
    expect(page.inside().loading).toBe(false)
    answer()
    await done
    expect(page.inside().entries).toHaveLength(1)
    expect(page.inside().error).toBeNull()
    expect(page.inside().uploadError).not.toBe('')
  })

  it('the tab is told of a copy given back, not of one refused', async () => {
    const onGivenBack = vi.fn()
    page = await mountPage(GameCopies, routes, '/platform/GBA/game/2/saves', { game: { tag: 'GBA', id: 2, rom: 'Zelda.gba' }, kind: 'save', onGivenBack })
    await page.act('giveBack', SAVE)
    expect(onGivenBack).toHaveBeenCalledTimes(1)
    reply = { status: 409, body: { error: 'the game is running' } }
    await page.act('giveBack', SAVE)
    expect(onGivenBack).toHaveBeenCalledTimes(1)
    expect(page.inside().error).not.toBe('')
    page.props.version = 1
    await settled()
    expect(page.inside().error).toBe('')
  })

  it('every tab, by the page of the game', () => {
    const view = readFileSync(resolve(__dirname, '../../views/GameDetailView.vue'), 'utf8')
    expect(view).toMatch(/function onChanged\(\) \{\s+version\.value\+\+/)
    for (const tab of ['SavesTab', 'StatesTab']) expect(view).toMatch(new RegExp(`<${tab} [^>]*:version="version" @changed="onChanged"`))
    for (const tab of ['SavesTab', 'StatesTab']) {
      const code = readFileSync(resolve(__dirname, `../../components/game/${tab}.vue`), 'utf8')
      expect(code).toMatch(/<GameCopies [^>]*:version="version" @given-back=/)
    }
  })

  it('a refusal that comes once the page is left is told all the same, without another ask', async () => {
    await open()
    let answer = () => {}
    const fetched = vi.fn(() => new Promise((r) => { answer = () => r(json(409, { error: 'the game is running' })) }))
    vi.stubGlobal('fetch', fetched)
    const done = page.act('giveBack', SAVE)
    await settled()
    await page.router.push('/platform/GBA')
    await settled()
    answer()
    await done
    expect(toastState.message).toContain('this game is open on the console')
    expect(fetched).toHaveBeenCalledTimes(1)
  })
})

describe('the states of a game read again', () => {
  const cores = (stamp: string) => ({ cores: [{ id: 'mgba', core: 'mGBA', resume: false, states: [{ stamp, size: 1 }] }] })
  const game = { tag: 'GBA', id: 2, rom: 'Zelda.gba' }
  const stamps = () => page.inside().cores.flatMap((c: { states: { stamp: string }[] }) => c.states.map((s) => s.stamp))

  it('the last reading wins, even when an older one ends after it', async () => {
    const answers: ((r: Response) => void)[] = []
    vi.stubGlobal('fetch', vi.fn((url: string) => url.includes('/thumb')
      ? Promise.resolve(json(404, {}))
      : new Promise<Response>((r) => { answers.push(r) })))
    page = await mountPage(StatesTab, routes, '/platform/GBA/game/2/states', { game, version: 0 })
    page.props.version = 1
    await settled()
    answers[1]!(json(200, cores('new')))
    await settled()
    answers[0]!(json(200, cores('old')))
    await settled()
    expect(stamps()).toEqual(['new'])
    expect(page.inside().loading).toBe(false)
  })

  it('a state that is deleted leaves the list at once, and the page is told', async () => {
    const onChanged = vi.fn()
    vi.stubGlobal('fetch', vi.fn(async (url: string) => url.includes('/thumb') ? json(404, {}) : json(200, cores('one'))))
    page = await mountPage(StatesTab, routes, '/platform/GBA/game/2/states', { game, version: 0, onChanged })
    await page.act('onDelete', 'mgba', 'one')
    expect(stamps()).toEqual([])
    expect(onChanged).toHaveBeenCalledTimes(1)
  })

  it('a reading that fails leaves the list on screen, and says so', async () => {
    vi.stubGlobal('fetch', vi.fn(async (url: string) => url.includes('/thumb') ? json(404, {}) : json(200, cores('one'))))
    page = await mountPage(StatesTab, routes, '/platform/GBA/game/2/states', { game, version: 0 })
    vi.stubGlobal('fetch', vi.fn(async () => json(503, { error: 'busy' })))
    page.props.version = 1
    await settled()
    expect(stamps()).toEqual(['one'])
    expect(page.inside().error).toBeNull()
    expect(page.inside().staleError).not.toBe('')
  })
})

describe('a copy in words', () => {
  it('is the file replaced by an upload', () => {
    expect(copyDetails(SAVE, false)).toBe('Replaced by an upload from this page · 128 KB')
    expect(copyDetails(SAVE, true)).toBe('.sav · Replaced by an upload from this page · 128 KB')
  })

  it('names the core and the date of a state', () => {
    expect(copyDetails(STATE, true)).toBe('mGBA · Resume state · Replaced by a restored copy · 128 KB')
    expect(copyDetails({ ...STATE, stamp: '2026-10-01_10-00-00' }, false)).toMatch(/^mGBA · State from October 1, 2026 at 10:00:00\sAM · /)
  })

  it('says before it is given back what it takes the place of', () => {
    expect(copyQuestion(STATE, false).body).toContain('the resume state')
    expect(copyQuestion(STATE, false).title).toContain('Restore the mGBA copy from')
    expect(copyQuestion({ ...STATE, stamp: '2026-10-01_10-00-00' }, false).body).toContain('the state from October 1, 2026')
    expect(copyQuestion(SAVE, true).title).toContain('Restore the .sav copy from')
  })

  it('says when it was kept before a linked game', () => {
    expect(copyDetails(copy('x', { origin: 'link' }), false)).toBe('Kept before a linked game · 128 KB')
    i18n.global.locale.value = 'fr'
    expect(copyDetails(copy('x', { origin: 'link' }), false)).toContain('Gardée avant une partie liée · ')
  })

  it('says it of a resume state the console kept by itself', () => {
    const kept = { ...STATE, origin: 'console' }
    expect(copyDetails(kept, false)).toBe('mGBA · Resume state · Kept by the console · 128 KB')
    expect(copyQuestion(kept, false).title).toContain('Restore the mGBA copy from')
    expect(copyQuestion(kept, false).body).toBe('It takes the place of the resume state. If there is one, a copy of it is kept first.')
  })

  it.each(['another', 'toString', ''])('keeps a neutral word for an origin the page does not know: "%s"', (origin) => {
    expect(copyDetails(copy('x', { origin }), false)).toBe('Automatic copy · 128 KB')
  })

  it('has its date in the language of the page', () => {
    i18n.global.locale.value = 'fr'
    expect(copyDate(SAVE)).toMatch(/^\d+ septembre 2026 à \d\d:\d\d$/)
  })
})
