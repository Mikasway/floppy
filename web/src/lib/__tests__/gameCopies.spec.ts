import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import * as client from '@/api/client'
import type { GameCopy } from '@/api/client'
import GameCopies from '@/components/game/GameCopies.vue'
import { i18n } from '@/i18n'
import { copyDate, copyDetails } from '@/lib/copies'
import { leaveStaleGame } from '@/lib/staleGame'
import { toastState } from '@/lib/toast'
import { mountPage } from './mountPage'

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

  it('are given back by their id, with the file of the game, and read again', async () => {
    await open()
    await page.act('giveBack', SAVE)
    expect(calls.map((c) => c.method)).toEqual(['GET', 'POST', 'GET'])
    expect(calls[1]).toEqual({ method: 'POST', what: '/api/games/GBA/2/copies', id: SAVE.id, rom: 'Zelda & co.gba' })
    expect(toastState.message).toBe('Save restored.')
  })

  it('are given back only once the user knows the current save is kept, and agrees', async () => {
    agreed = false
    await open()
    await page.act('giveBack', SAVE)
    expect(asked[0]!.body).toBe('A copy of the current save is kept first.')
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

describe('a copy in words', () => {
  it('is the file replaced by an upload', () => {
    expect(copyDetails(SAVE, false)).toBe('Replaced by an upload from this page · 128 KB')
    expect(copyDetails(SAVE, true)).toBe('.sav · Replaced by an upload from this page · 128 KB')
  })

  it('names the core and the date of a state', () => {
    expect(copyDetails(STATE, true)).toBe('mGBA · Resume state · Replaced by a copy given back · 128 KB')
    expect(copyDetails({ ...STATE, stamp: '2026-10-01_10-00-00' }, false)).toContain('mGBA · 2026-10-01 10:00:00 · ')
  })

  it.each(['link', 'toString', ''])('keeps a neutral word for an origin the page does not know: "%s"', (origin) => {
    expect(copyDetails(copy('x', { origin }), false)).toBe('Automatic copy · 128 KB')
  })

  it('has its date in the language of the page', () => {
    i18n.global.locale.value = 'fr'
    expect(copyDate(SAVE)).toMatch(/^\d+ septembre 2026 à \d\d:\d\d$/)
  })
})
