import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import GamesTab from '@/components/platform/GamesTab.vue'
import { mountPage, settled } from './mountPage'

const routes = [{ path: '/platform/:tag', name: 'platform', component: { template: '<i />' } }]
const row = (id: number) => ({ id, rom: `${id}.gba`, displayName: `Game ${id}`, savesCount: 0, statesCount: 0, guidesCount: 0 })
let deleted: string[]
/** Holds every deletion until it is let go. */
let held: Promise<void>
let letGo: () => void
let page: Awaited<ReturnType<typeof mountPage>>

beforeEach(async () => {
  deleted = []
  held = new Promise((r) => { letGo = r })
  vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} })
  vi.stubGlobal('localStorage', { setItem: () => {}, removeItem: () => {}, getItem: () => null })
  vi.stubGlobal('fetch', vi.fn(async (url: string, init?: RequestInit) => {
    const { pathname, searchParams } = new URL(url, 'http://console')
    if (init?.method !== 'DELETE') return Response.json({ games: [row(0), row(1), row(2)] })
    deleted.push(`${pathname.split('/').slice(-2).join('/')}${searchParams.has('purge') ? ' with its saves' : ''}`)
    await held
    return Response.json({ ok: true })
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
})
