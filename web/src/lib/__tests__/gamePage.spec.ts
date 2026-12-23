import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Component } from 'vue'
import * as client from '@/api/client'
import RenameDialog from '@/components/file/RenameDialog.vue'
import GuidesTab from '@/components/game/GuidesTab.vue'
import RomTab from '@/components/game/RomTab.vue'
import SavesTab from '@/components/game/SavesTab.vue'
import StatesTab from '@/components/game/StatesTab.vue'
import { leaveStaleGame } from '@/lib/staleGame'
import { toastState } from '@/lib/toast'
import GameDetailView from '@/views/GameDetailView.vue'
import GuideViewer from '@/views/GuideViewer.vue'
import { i18n } from '@/i18n'
import { mountPage, settled } from './mountPage'

/** Uploads go through an XMLHttpRequest, which only a browser has. */
vi.mock('@/api/upload', async (whole) => ({
  ...await whole<typeof import('@/api/upload')>(),
  post: async (path: string, body: ArrayBuffer) => {
    const res = await fetch(path, { method: 'POST', body })
    return { status: res.status, body: await res.text() }
  },
}))
vi.mock('@/lib/confirm', () => ({ confirm: async () => true }))
i18n.global.locale.value = 'en'

const nowhere = { template: '<i />' }
const GAME = { path: '/platform/:tag/game/:id/:tab?', name: 'game', component: nowhere }
const GUIDE = { path: '/platform/:tag/game/:id/guides/:file', name: 'guide-view', component: nowhere }
const LISTS = [
  { path: '/platform/:tag', name: 'platform', component: nowhere },
  { path: '/dashboard/:tab?', name: 'dashboard', component: nowhere },
]
const CHANGED = 'The game list changed on the console, so nothing was changed. Open the game again, then retry.'

/** A card like the console's: a game is only known by its place in the list, sorted again at every ask. */
let card: string[]
/** What was changed on the card, by the file really touched. */
let touched: string[]
/** Every ask about one game: with its file name or not. */
let asks: string[]
/** The asks the console is too busy for. */
let busy: (method: string) => boolean
let onRenamed: () => void

const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status })
const stem = (rom: string) => rom.replace(/\.[^.]+$/, '')

async function answer(url: string, init?: RequestInit): Promise<Response> {
  const { pathname, searchParams } = new URL(url, 'http://console')
  const method = init?.method ?? 'GET'
  if (busy(method)) return json(503, { error: 'busy' })
  card.sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase()))
  const row = (rom: string, id: number) => ({ id, rom, displayName: stem(rom), cartUrl: `/cart/${id}?v=1`, hasArt: true })
  const [, , , , place, what] = pathname.split('/')
  if (place === undefined) return json(200, { games: card.map(row) })
  asks.push(`${method} ${what ?? 'game'} ${searchParams.get('rom')}`)
  const id = Number(place)
  const rom = card[id]
  if (searchParams.has('rom') && searchParams.get('rom') !== rom) return json(409, { error: 'the game at that id has changed' })
  if (!rom) return json(404, { error: 'game not found' })
  if (method === 'GET') {
    if (!what) return json(200, row(rom, id))
    return json(200, { files: [{ name: `${stem(rom)}.sav`, size: 1, modified: 0 }], cores: [] })
  }
  touched.push(`${method} ${what ?? 'game'} ${rom}`)
  if (what === 'rename') {
    const name = searchParams.get('name')!
    card[id] = name.endsWith('.gba') ? name : `${name}.gba`
    onRenamed()
  }
  if (!what) card.splice(id, 1)
  return json(200, { ok: true })
}

let page: Awaited<ReturnType<typeof mountPage>>
const shows = () => page.inside().game?.displayName
/** Opens the page, or one of its tabs as the page does. */
async function open(path: string, component: Component = GameDetailView, props = {}, route = GAME) {
  page = await mountPage(component, [route, GAME, GUIDE, ...LISTS].filter((r, i, all) => all.indexOf(r) === i), path, props)
  client.setStaleListHandler?.(leaveStaleGame(page.router))
}

beforeEach(() => {
  card = ['Advance Wars.gba', 'Metroid.gba', 'Zelda.gba']
  touched = []
  asks = []
  busy = () => false
  onRenamed = () => {}
  toastState.message = null
  vi.stubGlobal('localStorage', { setItem: () => {}, removeItem: () => {}, getItem: () => null })
  vi.stubGlobal('fetch', vi.fn(answer))
})
afterEach(() => {
  page.close()
  vi.unstubAllGlobals()
})

describe('the page of a game that was renamed', () => {
  it('follows it to its new place in the list', async () => {
    await open('/platform/GBA/game/0?page=2')
    await page.act('onRenameGame', 'Yoshi')
    expect(shows()).toBe('Yoshi')
    expect(page.at()).toBe('/platform/GBA/game/1?page=2')
    expect(page.inside().showRename).toBe(false)
  })

  it('then acts on that game, never on the one that took its place', async () => {
    await open('/platform/GBA/game/0')
    await page.act('onRenameGame', 'Yoshi')
    await page.act('onDeleteArt')
    await page.act('onRenameGame', 'Zoo')
    await page.act('confirmDelete')
    expect(touched).toEqual([
      'POST rename Advance Wars.gba', 'DELETE art Yoshi.gba', 'POST rename Yoshi.gba', 'DELETE game Zoo.gba',
    ])
    expect(card).toEqual(['Metroid.gba', 'Zelda.gba'])
    expect(page.at()).toBe('/platform/GBA')
  })

  it('stays where it is when the order does not change', async () => {
    await open('/platform/GBA/game/1/saves')
    await page.act('onRenameGame', 'Metroid Fusion')
    expect(shows()).toBe('Metroid Fusion')
    expect(page.at()).toBe('/platform/GBA/game/1/saves')
  })

  it.each([
    ['the console gave it a name the page does not expect', 'Yoshi', () => { card[0] = 'Other name.gba' }],
    ['two games could be the renamed one', 'Yoshi.gba', () => { card.push('Yoshi.gba.gba') }],
    ['the list cannot be read again', 'Yoshi', () => { busy = (method) => method === 'GET' }],
  ])('goes back to the list, and says it is renamed, when %s', async (_, name, then) => {
    onRenamed = then
    await open('/platform/GBA/game/0?page=2')
    await page.act('onRenameGame', name)
    expect(page.at()).toBe('/platform/GBA?page=2')
    expect(toastState.message).toBe('Game renamed. Find it in the list.')
  })

  it('stays there when what was asked under its old name comes back refused', async () => {
    await open('/platform/GBA/game/1/states')
    let arrive = () => {}
    vi.stubGlobal('fetch', (url: string, init?: RequestInit) => url.includes('/thumb')
      ? new Promise((r) => { arrive = () => r(answer(url, init)) })
      : answer(url, init))
    const thumb = client.gameStateThumbBlob({ tag: 'GBA', id: 1, rom: 'Metroid.gba' }, 'mgba', 'x').catch((e: unknown) => e)
    await page.act('onRenameGame', 'Metroid Fusion')
    arrive()
    expect(await thumb).toBeInstanceOf(client.StaleListError)
    await settled()
    expect(page.at()).toBe('/platform/GBA/game/1/states')
    expect(toastState.message).toBeNull()
  })

  it('is renamed once, however many times the key repeats', async () => {
    const asked = vi.fn()
    await open('/platform/GBA/game/1', RenameDialog, { currentName: 'Metroid', onRename: asked })
    page.inside().name = 'Yoshi'
    await page.act('submit')
    await page.act('submit')
    expect(asked).toHaveBeenCalledExactlyOnceWith('Yoshi')
  })

  it('still leaves for the list later, when the rename changed nothing', async () => {
    await open('/platform/GBA/game/1')
    await page.act('onRenameGame', 'Metroid.gba')
    card.push('Bomberman.gba')
    await page.act('onDeleteArt')
    expect(page.at()).toBe('/platform/GBA')
  })

  it('a guide opened again under the old name leads to the list', async () => {
    await open('/platform/GBA/game/1')
    await page.act('onRenameGame', 'Metroid Fusion')
    await page.router.push('/platform/GBA/game/1/guides/Metroid.txt')
    await client.getGame('GBA', 1, 'Metroid.gba').catch(() => {})
    await settled()
    expect(page.at()).toBe('/platform/GBA')
  })

  it('is asked again by its name when its page could not be read', async () => {
    await open('/platform/GBA/game/0')
    const real = fetch
    vi.stubGlobal('fetch', (url: string, init?: RequestInit) => url.includes('/1?') ? json(503, { error: 'busy' }) : real(url, init))
    await page.act('onRenameGame', 'Yoshi')
    expect(page.inside().error).toBe('Failed to load game')
    vi.stubGlobal('fetch', real)
    asks = []
    await page.act('loadGame')
    expect(asks).toEqual(['GET game Yoshi.gba'])
    expect(shows()).toBe('Yoshi')
  })

  it('leaves the user on the login page when the PIN is refused just after', async () => {
    const out = vi.fn()
    client.setUnauthorizedHandler(out)
    onRenamed = () => vi.stubGlobal('fetch', async () => json(429, {}))
    await open('/platform/GBA/game/0')
    await page.act('onRenameGame', 'Yoshi')
    expect(out).toHaveBeenCalledWith('Locked')
    expect(page.at()).toBe('/platform/GBA/game/0')
    expect(page.inside().uploadError).toBe('')
  })

  it('stays with the reason when the rename is refused', async () => {
    await open('/platform/GBA/game/0')
    busy = (method) => method === 'POST'
    await page.act('onRenameGame', 'Yoshi')
    expect(page.inside().uploadError).toContain('Failed to rename game: the console is busy')
    expect(shows()).toBe('Advance Wars')
  })
})

const png = () => ({ target: { files: [new File(['x'], 'a.png')], value: '' } })
const save = () => ({ target: { files: [new File(['x'], 'a.sav')], value: '' } })
const guide = () => ({ target: { files: [new File(['x'], 'a.txt')], value: '' } })
const metroid = { game: { tag: 'GBA', id: 1, rom: 'Metroid.gba' } }

describe('a list that changed while the page of a game was open', () => {
  const file = { name: 'Metroid.sav', size: 1, modified: 0 }
  const actions: [string, Component, string, unknown[]][] = [
    ['rename', GameDetailView, 'onRenameGame', ['Kirby']],
    ['label removal', GameDetailView, 'onDeleteArt', []],
    ['label search', GameDetailView, 'onFetchArt', []],
    ['label upload', GameDetailView, 'onLabelPicked', [png()]],
    ['deletion', GameDetailView, 'confirmDelete', []],
    ['save upload', SavesTab, 'picked', [save()]],
    ['save deletion', SavesTab, 'onDelete', [file]],
    ['save download', SavesTab, 'onDownload', [file]],
    ['guide upload', GuidesTab, 'picked', [guide()]],
    ['guide deletion', GuidesTab, 'onDelete', [file]],
    ['guide download', GuidesTab, 'onDownload', [file]],
    ['state deletion', StatesTab, 'onDelete', ['mgba', 'resume']],
    ['state download', StatesTab, 'onDownload', ['mgba', 'resume']],
    ['game download', RomTab, 'onDownload', [{ path: 'Metroid.gba', name: 'Metroid.gba' }]],
  ]
  const changes: [string, () => void][] = [
    ['another game has its place', () => card.push('Bomberman.gba')],
    ['its place is gone', () => { card = ['Advance Wars.gba'] }],
  ]

  describe.each(changes)('%s', (_, change) => {
    it.each(actions)('%s: touches no game, asks once, goes back to the list and says why', async (_, component, action, args) => {
      await open('/platform/GBA/game/1?page=2', component, component === GameDetailView ? {} : metroid)
      change()
      asks = []
      await page.act(action, ...args)
      expect(touched).toEqual([])
      expect(asks).toHaveLength(1)
      expect(page.at()).toBe('/platform/GBA?page=2')
      expect(toastState.message).toBe(CHANGED)
    })
  })

  it.each([SavesTab, GuidesTab, StatesTab, RomTab])('a tab opened later never shows the files of another game', async (tab) => {
    card.push('Bomberman.gba')
    await open('/platform/GBA/game/1', nowhere)
    page.close()
    client.setStaleListHandler?.(() => {})
    page = await mountPage(tab, [GAME, ...LISTS], '/platform/GBA/game/1', metroid)
    expect(JSON.stringify([page.inside().entries, page.inside().files, page.inside().cores])).not.toContain('Bomberman')
    expect(page.inside().error).not.toBeNull()
  })

  it('a guide is never read from another game', async () => {
    card.push('Bomberman.gba')
    await open('/platform/GBA/game/1/guides/Metroid.txt?rom=Metroid.gba', GuideViewer, {}, GUIDE)
    expect(page.inside().text).toBe('')
    expect(asks).toEqual(['GET game Metroid.gba'])
  })

  it('leaves the user where they went meanwhile', async () => {
    await open('/platform/GBA/game/1')
    card.splice(1, 1)
    let arrive = () => {}
    vi.stubGlobal('fetch', (url: string, init?: RequestInit) =>
      new Promise((r) => { arrive = () => r(answer(url, init)) }))
    const asked = page.act('onDeleteArt')
    await settled()
    await page.router.push('/dashboard')
    arrive()
    await asked
    expect(page.at()).toBe('/dashboard')
    expect(toastState.message).toBeNull()
  })

  it.each([['during the search', true], ['just after it', false]])('never leaves the label search running on screen when the game went %s', async (_, during) => {
    await open('/platform/GBA/game/1')
    let arrive = () => {}
    vi.stubGlobal('fetch', (url: string, init?: RequestInit) =>
      new Promise((r) => { arrive = () => r(answer(url, init)) }))
    const asked = page.act('onFetchArt')
    await settled()
    expect(toastState.working).toBe(true)
    await page.router.push('/platform/GBA')
    if (during) card.splice(1, 1)
    arrive()
    await settled()
    if (!during) card.splice(1, 1)
    arrive()
    await asked
    expect(toastState.working).toBe(false)
  })

  it('another game opened by its address is read anew', async () => {
    await open('/platform/GBA/game/1')
    await page.router.push('/platform/GBA/game/2')
    await settled()
    expect(shows()).toBe('Zelda')
  })
})
