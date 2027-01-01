import { afterEach, describe, expect, it, vi } from 'vitest'
import AppHeader from '@/components/layout/AppHeader.vue'
import { mountPage } from './mountPage'

const page = { template: '<i />' }
const tabAt = async (path: string, name: string) => {
  const here = await mountPage(AppHeader, [{ path, name, component: page }], path)
  const tab = here.inside().current
  here.close()
  return tab
}

afterEach(() => vi.unstubAllGlobals())

describe('the tab lit in the header', () => {
  it('is Tools on every page Tools opens', async () => {
    for (const name of ['readable-formats', 'year-review', 'game-batch', 'game-pictures', 'tools-files']) {
      expect(await tabAt('/here', name), name).toBe('tools')
    }
  })
  it('is Games on a game', async () => {
    expect(await tabAt('/here', 'game')).toBe('games')
  })
})
