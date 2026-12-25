import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import GamesTab from '@/components/platform/GamesTab.vue'
import { i18n } from '@/i18n'
import { mountPage, settled } from './mountPage'

const routes = [{ path: '/platform/:tag', name: 'platform', component: { template: '<i />' } }]
const row = (rom: string, id: number) => ({ id, rom, displayName: rom.slice(0, -4), savesCount: 0, statesCount: 0, guidesCount: 0 })
/** The games of the console, known by their place in the list. */
let card: string[]
let deleted: string[]
/** The files really touched. */
let touched: string[]
let refused: boolean
let renamed: () => void
/** Holds every deletion until it is let go. */
let held: Promise<void>
let letGo: () => void
let page: Awaited<ReturnType<typeof mountPage>>

beforeEach(async () => {
  card = ['Bomberman.gba', 'Castlevania.gba', 'Zelda.gba']
  deleted = []
  touched = []
  refused = false
  renamed = () => {}
  held = new Promise((r) => { letGo = r })
  vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} })
  vi.stubGlobal('localStorage', { setItem: () => {}, removeItem: () => {}, getItem: () => null })
  vi.stubGlobal('fetch', vi.fn(async (url: string, init?: RequestInit) => {
    const { pathname, searchParams } = new URL(url, 'http://console')
    if (!init?.method || init.method === 'GET') return Response.json({ games: card.map(row) })
    touched.push(searchParams.get('rom')!)
    if (init.method !== 'DELETE') {
      renamed()
      return Response.json({ ok: true })
    }
    deleted.push(`${pathname.split('/').slice(-2).join('/')}${searchParams.has('purge') ? ' with its saves' : ''}`)
    await held
    return refused ? Response.json({ error: 'x' }, { status: 500 }) : Response.json({ ok: true })
  }))
  page = await mountPage(GamesTab, routes, '/platform/GBA')
  for (const id of [0, 1]) page.inside().selectedGameIds.add(id)
  page.inside().deletePromptOpen = true
})
afterEach(() => {
  page.close()
  vi.unstubAllGlobals()
})

describe('games deleted together', () => {
  it('all keep their saves, even when the box is ticked meanwhile', async () => {
    const done = page.act('onDelete')
    await settled()
    page.inside().purge = true
    letGo()
    await done
    expect(deleted).toEqual(['GBA/1', 'GBA/0'])
  })

  it('all lose their saves, even when the box is cleared meanwhile', async () => {
    page.inside().purge = true
    const done = page.act('onDelete')
    await settled()
    page.inside().purge = false
    letGo()
    await done
    expect(deleted).toEqual(['GBA/1 with its saves', 'GBA/0 with its saves'])
  })

  it('are asked for once, whatever is pressed again', async () => {
    const done = Promise.all([page.act('onDelete'), page.act('onDelete')])
    await settled()
    letGo()
    await done
    expect(deleted).toEqual(['GBA/1', 'GBA/0'])
  })

  it('all go from the console they were picked on', async () => {
    const done = page.act('onDelete')
    await settled()
    await page.router.push('/platform/GB')
    letGo()
    await done
    expect(deleted).toEqual(['GBA/1', 'GBA/0'])
  })

  it('keep the question open until it is done', async () => {
    const done = page.act('onDelete')
    await settled()
    page.inside().closeDelete()
    expect(page.inside().deletePromptOpen).toBe(true)
    letGo()
    await done
    expect(page.inside().deletePromptOpen).toBe(false)
  })

  it('leave no word of a failure before', async () => {
    refused = true
    letGo()
    await page.act('onDelete')
    expect(page.inside().error).toBeTruthy()
    refused = false
    page.inside().selectedGameIds.add(2)
    await page.act('askDelete')
    await page.act('onDelete')
    expect(page.inside().error).toBeNull()
  })

  it('leave the word of an upload that failed behind the question', async () => {
    await page.act('askDelete')
    page.inside().error = 'The upload failed'
    letGo()
    await page.act('onDelete')
    expect(deleted).toHaveLength(2)
    expect(page.inside().error).toBe('The upload failed')
  })
})

describe('games picked before the list changes places', () => {
  beforeEach(async () => {
    letGo()
    // Sent meanwhile, and first in the list.
    card = ['Advance Wars.gba', ...card]
  })

  it('are still those deleted', async () => {
    await page.act('reload')
    await page.act('onDelete')
    expect(touched).toEqual(['Castlevania.gba', 'Bomberman.gba'])
  })

  it('are no more picked once they are gone', async () => {
    card = ['Advance Wars.gba', 'Castlevania.gba', 'Zelda.gba']
    await page.act('reload')
    await page.act('onDelete')
    expect(touched).toEqual(['Castlevania.gba'])
  })

  it('are still the one renamed', async () => {
    page.inside().selectedGameIds.delete(1)
    await page.act('reload')
    await page.act('onRename', 'Dynablaster')
    expect(touched).toEqual(['Bomberman.gba'])
  })

  it('say so, and close the question, once none is left', async () => {
    card = ['Advance Wars.gba', 'Zelda.gba']
    await page.act('reload')
    expect(page.inside().deletePromptOpen).toBe(false)
    expect(page.inside().error).toBe(i18n.global.t('platform.staleList'))
    expect(touched).toEqual([])
  })

  it('say so, and do not ask for the name of the next one picked', async () => {
    page.inside().deletePromptOpen = false
    page.inside().selectedGameIds.delete(1)
    page.inside().renamePromptOpen = true
    card = ['Advance Wars.gba', 'Castlevania.gba', 'Zelda.gba']
    await page.act('reload')
    expect(page.inside().renamePromptOpen).toBe(false)
    expect(page.inside().error).toBe(i18n.global.t('platform.staleList'))
  })

  it('say nothing of the one just renamed', async () => {
    page.inside().deletePromptOpen = false
    page.inside().selectedGameIds.delete(1)
    page.inside().renamePromptOpen = true
    renamed = () => { card = ['Castlevania.gba', 'Dynablaster.gba', 'Zelda.gba'] }
    await page.act('onRename', 'Dynablaster')
    expect(page.inside().renamePromptOpen).toBe(false)
    expect(page.inside().error).toBeNull()
  })

  it('are not joined by the neighbour of one still held down', async () => {
    let hold: (() => void) | undefined
    vi.stubGlobal('window', { setTimeout: (job: () => void) => { hold = job; return 7 }, removeEventListener: () => {} })
    vi.stubGlobal('clearTimeout', () => { hold = undefined })
    page.inside().startPressGame(2)
    expect(hold).toBeDefined()
    await page.act('reload')
    hold?.()
    expect([...page.inside().selectedGameIds]).toEqual([1, 2])
  })
})
