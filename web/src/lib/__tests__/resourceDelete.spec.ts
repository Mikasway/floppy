import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import ResourceTab from '@/components/platform/ResourceTab.vue'
import { mountPage, settled } from './mountPage'

vi.mock('@/lib/confirm', () => ({ confirm: async () => true }))

const routes = [{ path: '/platform/:tag/bezels', name: 'platform-bezels', component: { template: '<i />' } }]
let card: Record<string, string[]>
/** Holds the next deletion until it is let go. */
let held: Promise<void>
let letGo: () => void
let page: Awaited<ReturnType<typeof mountPage>>

beforeEach(async () => {
  card = { GBA: ['a.png', 'b.png', 'c.png'], GB: ['a.png', 'b.png', 'c.png'] }
  held = new Promise((r) => { letGo = r })
  vi.stubGlobal('localStorage', { setItem: () => {}, removeItem: () => {}, getItem: () => null })
  vi.stubGlobal('fetch', vi.fn(async (url: string, init?: RequestInit) => {
    const [, , , tag, name] = new URL(url, 'http://console').pathname.split('/')
    if (init?.method === 'DELETE') {
      await held
      card[tag!] = card[tag!]!.filter((n) => n !== name)
      return new Response('{"ok":true}')
    }
    const entries = (card[tag!] ?? []).map((n) => ({ name: n, type: 'file', size: 1 }))
    return new Response(JSON.stringify({ path: '', entries }))
  }))
  page = await mountPage(ResourceTab, routes, '/platform/GBA/bezels', { resource: 'overlays' })
})
afterEach(() => {
  page.close()
  vi.unstubAllGlobals()
})

describe('files deleted together', () => {
  it('all go from the folder they were picked in, even when another console is opened meanwhile', async () => {
    await page.act('toggleSelect', 'a.png')
    await page.act('toggleSelect', 'b.png')
    const done = page.act('deleteSelected')
    await settled()
    await page.router.push('/platform/GB/bezels')
    await settled()
    letGo()
    await done
    await settled()
    expect(card).toEqual({ GBA: ['c.png'], GB: ['a.png', 'b.png', 'c.png'] })
    expect((page.inside().entries as { name: string }[]).map((e) => e.name)).toEqual(['a.png', 'b.png', 'c.png'])
  })
})
