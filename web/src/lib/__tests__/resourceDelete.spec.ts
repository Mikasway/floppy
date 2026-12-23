import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import ResourceTab from '@/components/platform/ResourceTab.vue'
import { mountPage, settled } from './mountPage'

const sentTo: string[] = []
vi.mock('@/api/upload', async (whole) => ({
  ...await whole<typeof import('@/api/upload')>(),
  ensureRoom: async () => {},
  uploadFiles: (_: string, folder: string[], [file]: File[]) => {
    sentTo.push([...folder, file!.name].join('/'))
    return { promise: held }
  },
}))
vi.mock('@/lib/confirm', () => ({ confirm: async () => true }))

const routes = [{ path: '/platform/:tag/bezels', name: 'platform-bezels', component: { template: '<i />' } }]
let card: Record<string, string[]>
/** Holds the next deletion until it is let go. */
let held: Promise<void>
let letGo: () => void
let refuse: boolean
let page: Awaited<ReturnType<typeof mountPage>>

beforeEach(async () => {
  refuse = false
  card = { GBA: ['a.png', 'b.png', 'c.png'], GB: ['a.png', 'b.png', 'c.png'] }
  held = new Promise((r) => { letGo = r })
  vi.stubGlobal('localStorage', { setItem: () => {}, removeItem: () => {}, getItem: () => null })
  vi.stubGlobal('fetch', vi.fn(async (url: string, init?: RequestInit) => {
    const [, , , tag, name] = new URL(url, 'http://console').pathname.split('/')
    if (init?.method === 'DELETE') {
      await held
      if (refuse) return new Response('{"error":"the card is read-only"}', { status: 403 })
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

describe('files sent together', () => {
  it('all go to the folder they were dropped in, even when another console is opened meanwhile', async () => {
    const done = page.act('doUpload', [new File([''], 'x.png'), new File([''], 'y.png')])
    await settled()
    await page.router.push('/platform/GB/bezels')
    await settled()
    letGo()
    await done
    expect(sentTo).toEqual(['GBA/x.png', 'GBA/y.png'])
  })
})

describe('files deleted together', () => {
  it('a refusal after another console was opened leaves the list of that one', async () => {
    await page.act('toggleSelect', 'a.png')
    const done = page.act('deleteSelected')
    await settled()
    await page.router.push('/platform/GB/bezels')
    await settled()
    await page.act('toggleSelect', 'b.png')
    refuse = true
    letGo()
    await done
    expect(page.inside().entries).toHaveLength(3)
    expect([...page.inside().selected as Set<string>]).toEqual(['b.png'])
    expect(page.inside().error).not.toBe('')
  })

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
