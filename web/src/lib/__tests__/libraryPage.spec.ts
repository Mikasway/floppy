import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import ImportLibrary from '@/components/tools/ImportLibrary.vue'
import LibraryPreview from '@/components/tools/LibraryPreview.vue'
import LibraryProgress from '@/components/tools/LibraryProgress.vue'
import MovingBag from '@/components/tools/MovingBag.vue'
import GameAbout from '@/components/game/GameAbout.vue'
import { i18n } from '@/i18n'
import en from '@/i18n/en'
import type { Plan } from '@/lib/library/plan'
import { emptyTally } from '@/lib/library/send'
import { toastState } from '@/lib/toast'
import { mountPage, settled } from './mountPage'

const questions = vi.hoisted((): { title: string; body?: string }[] => [])
vi.mock('@/lib/confirm', () => ({ confirm: async (question: { title: string; body?: string }) => !!questions.push(question) }))
const text = en.tools.library
const routes = [{ path: '/dashboard/tools', name: 'tools', component: { template: '<i />' } }]
const PNG = '\x89PNG\r\n\x1a\n....'

interface Card { rom: string; hasArt?: boolean; hasAbout?: boolean }
let card: Record<string, Card[]>
let sent: string[]
/** What the console answers to the sends, one after the other: what is on the card once there is no more. */
let answers: ([number, string] | 'cut')[]
let hold: Promise<void> | undefined

const stem = (rom: string) => rom.replace(/\.[^.]+$/, '')

class FakeXhr extends EventTarget {
  upload = new EventTarget()
  status = 0
  responseText = ''
  private url = ''
  open(_: string, url: string) { this.url = url }
  setRequestHeader() {}
  abort() { this.dispatchEvent(new Event('abort')) }
  async send(body: ArrayBuffer) {
    await hold
    const { pathname, searchParams } = new URL(this.url, 'http://c')
    const [, , , tag, id, what] = pathname.split('/')
    const how = [...searchParams.keys()].filter((key) => key !== 'rom').join('+')
    sent.push(`${tag}/${id} ${what} ${how} ${searchParams.get('rom')}${what === 'about' ? ` "${new TextDecoder().decode(body)}"` : ''}`)
    const next = answers.shift()
    if (next === 'cut') return void this.dispatchEvent(new Event('error'))
    const [status, error] = next ?? [200, '']
    this.status = status
    this.responseText = JSON.stringify(error ? { error } : { ok: true })
    this.dispatchEvent(new Event('load'))
  }
}

const file = (path: string, data: string) => Object.defineProperty(
  new File([Uint8Array.from(data, (c) => c.charCodeAt(0))], path.split('/').pop()!), 'webkitRelativePath', { value: path })
const game = (rom: string, more = '') => `<game><path>./${rom}</path>${more}</game>`
const both = (name: string) => `<desc>About ${name}</desc><image>./${name}.png</image>`
/** A folder with three games of the Super Nintendo, each with a picture and a description. */
const folder = () => [
  file('lib/snes/gamelist.xml', ['A', 'B', 'C'].map((n) => game(`${n}.sfc`, both(n))).join('')),
  ...['A', 'B', 'C'].map((n) => file(`lib/snes/${n}.png`, PNG)),
]

beforeEach(() => {
  i18n.global.locale.value = 'en'
  card = { SNES: [{ rom: 'A.sfc' }, { rom: 'B.sfc' }, { rom: 'C.sfc' }] }
  sent = []
  answers = []
  hold = undefined
  vi.stubGlobal('localStorage', { setItem: () => {}, removeItem: () => {}, getItem: () => null })
  vi.stubGlobal('XMLHttpRequest', FakeXhr)
  vi.stubGlobal('createImageBitmap', async (one: File) => {
    if (one.name === 'broken.png') throw new Error('not a picture')
    return { width: 10, height: 20, close: () => {} }
  })
  vi.stubGlobal('fetch', vi.fn(async (url: string) => {
    const tag = url.split('/').pop()!
    if (!card[tag]) return Response.json({ error: 'platform not found' }, { status: 404 })
    return Response.json({ displayName: `Name of ${tag}`, games: card[tag].map(({ rom, hasArt = false, hasAbout = false }, id) => ({ id, rom, displayName: stem(rom), hasArt, hasAbout })) })
  }))
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

async function open() {
  const page = await mountPage(ImportLibrary, routes, '/dashboard/tools')
  // A page has a canvas: it draws nothing here.
  Object.assign(document, { createElement: () => ({ getContext: () => ({ drawImage: () => {} }), toBlob: (done: (png: Blob) => void) => done(new Blob(['png'])) }) })
  return page
}
type Page = Awaited<ReturnType<typeof open>>
const plan = (page: Page) => page.inside().plan as Plan
const all = (page: Page) => plan(page).shelves.flatMap(({ gifts }) => gifts)
const left = ({ inside }: Page) => [inside().step, inside().halt, inside().tally]

describe('a library on the page', () => {
  it('sends to each game what it lacks, and never asks to write over anything', async () => {
    card.SNES = [{ rom: 'A.sfc' }, { rom: 'B.sfc', hasArt: true }, { rom: 'C.sfc', hasArt: true, hasAbout: true }]
    const page = await open()
    await page.act('take', folder())
    expect(page.inside().step).toBe('preview')
    expect(plan(page).shelves.map(({ name, gifts }) => [name, gifts.length])).toEqual([['Name of SNES', 2]])
    expect(plan(page).kept.map(({ game, picture, about }) => [game.name, picture, about])).toEqual([['B', 'kept', 'added'], ['C', 'kept', 'kept']])
    expect(sent).toEqual([])
    await page.act('send', all(page))
    expect(sent).toEqual(['SNES/0 art new+whole A.sfc', 'SNES/0 about new A.sfc "About A"', 'SNES/1 about new B.sfc "About B"'])
    expect(left(page)).toEqual(['done', null, { ...emptyTally(), games: 2, pictures: 1, abouts: 2 }])
    page.close()
  })

  it('lays a logo as one, and a box whole', async () => {
    card = { GBA: [{ rom: 'A.gba' }, { rom: 'B.gba' }] }
    const page = await open()
    await page.act('take', [
      file('lib/gba/gamelist.xml', game('A.gba', '<marquee>./l.png</marquee><image>./b.png</image>') + game('B.gba', '<image>./b.png</image>')),
      file('lib/gba/l.png', PNG), file('lib/gba/b.png', PNG),
    ])
    await page.act('send', all(page))
    expect(sent).toEqual(['GBA/0 art new+logo A.gba', 'GBA/1 art new+whole B.gba'])
    page.close()
  })

  it('says why when there is nothing to preview', async () => {
    const page = await open()
    await page.act('take', [file('lib/photos/a.png', PNG)])
    expect([page.inside().step, page.inside().error]).toEqual(['idle', text.none])
    await page.act('take', [file('lib/snes/gamelist.xml', '<!DOCTYPE a>')])
    expect(page.inside().error).toMatch(/^1 list of games/)
    const gone = Object.assign(folder()[0]!, { text: () => Promise.reject(new DOMException('gone', 'NotFoundError')) })
    await page.act('take', [gone])
    expect(page.inside().error).toBe(text.unread)
    vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('offline')))
    await page.act('take', folder())
    expect([page.inside().step, page.inside().error]).toEqual(['idle', text.lost])
    page.close()
  })

  it('counts apart the games and pictures it cannot use, those of an unknown system too', async () => {
    card.SNES = [{ rom: 'A.sfc' }, { rom: 'B (France).sfc' }]
    const page = await open()
    await page.act('take', [
      file('lib/snes/gamelist.xml', game('A.sfc', '<image>./A.gif</image>') + game('B (USA).sfc', '<desc>b</desc>') + game('Z.sfc')),
      file('lib/snes/A.gif', 'GIF89a'), file('lib/psp/gamelist.xml', game('P.iso')),
    ])
    const { shelves, twins, absent, leftPictures, games } = plan(page)
    expect([shelves, twins.map((one) => [one.from, one.game.name]), absent, leftPictures, games]).toEqual([[], [['B (USA)', 'B (France)']], 2, 1, 4])
    page.close()
  })

  it('keeps what came to the console since the preview', async () => {
    const page = await open()
    await page.act('take', folder())
    answers = [[409, 'a file with that name exists'], [409, 'a file with that name exists']]
    await page.act('send', all(page))
    expect(left(page)).toEqual(['done', null, { ...emptyTally(), games: 3, pictures: 2, abouts: 2, keptPictures: 1, keptAbouts: 1 }])
    page.close()
  })

  it('follows a game that changed place, and counts one that is gone', async () => {
    const page = await open()
    await page.act('take', folder())
    card.SNES = [{ rom: '0.sfc' }, { rom: 'A.sfc' }, { rom: 'C.sfc' }]
    const moved: [number, string] = [409, 'the game at that id has changed']
    answers = [moved, [200, ''], [200, ''], moved]
    await page.act('send', all(page))
    expect(sent.slice(0, 5)).toEqual(['SNES/0 art new+whole A.sfc', 'SNES/1 art new+whole A.sfc', 'SNES/1 about new A.sfc "About A"', 'SNES/1 art new+whole B.sfc', 'SNES/2 art new+whole C.sfc'])
    expect(left(page)).toEqual(['done', null, { ...emptyTally(), games: 3, pictures: 2, abouts: 2, missing: 1 }])
    page.close()
  })

  it('goes on past a picture that cannot be drawn', async () => {
    const page = await open()
    await page.act('take', [file('lib/snes/gamelist.xml', game('A.sfc', '<desc>a</desc><image>./broken.png</image>') + game('B.sfc', '<desc>b</desc>')), file('lib/snes/broken.png', PNG)])
    answers = [[200, ''], [400, 'bad request']]
    await page.act('send', all(page))
    expect(left(page)).toEqual(['done', null, { ...emptyTally(), games: 2, abouts: 1, unread: 2 }])
    page.close()
  })

  it('ends at the first refusal of the card, and says how far it went', async () => {
    for (const [status, halt] of [[507, 'room'], [500, 'card'], [403, 'card']] as const) {
      sent = []
      const page = await open()
      await page.act('take', folder())
      answers = [[200, ''], [200, ''], [status, 'x']]
      await page.act('send', all(page))
      expect([sent.length, ...left(page)]).toEqual([3, 'stopped', halt, { ...emptyTally(), games: 1, pictures: 1, abouts: 1 }])
      page.close()
    }
  })

  it('sends again what a cut link may have lost, then gives up', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
    const page = await open()
    await page.act('take', folder())
    const gifts = all(page)
    // It had arrived before the cut: the picture there is ours.
    answers = ['cut', [409, 'a file with that name exists'], [200, ''], 'cut', [503, 'busy'], 'cut']
    const sending = page.act('send', gifts)
    for (let i = 0; i < 5; i++) {
      await settled()
      await vi.advanceTimersByTimeAsync(2000)
    }
    await sending
    expect([sent.length, ...left(page)]).toEqual([6, 'stopped', 'lost', { ...emptyTally(), games: 1, pictures: 1, abouts: 1 }])
    page.close()
  })

  it('stops after the game under way, when asked or when the page is left', async () => {
    for (const how of ['stop', 'leave'] as const) {
      sent = []
      let go = () => {}
      const page = await open()
      await page.act('take', folder())
      hold = new Promise((r) => { go = r })
      const sending = page.act('send', all(page))
      await settled()
      if (how === 'stop') await page.act('stop')
      else page.close()
      go()
      await sending
      expect(sent).toHaveLength(2)
      if (how === 'stop') {
        expect(left(page).slice(0, 2)).toEqual(['stopped', null])
        page.close()
      } else expect(toastState.message).toBe(text.stoppedTitle)
      hold = undefined
    }
  })

  it('and the moving bag wait for each other', async () => {
    const [page, bag] = [await open(), await mountPage(MovingBag, routes, '/dashboard/tools')]
    await page.act('take', folder())
    expect([page.inside().busy, bag.inside().busy]).toEqual([true, true])
    // Another folder does not take the place of the one on screen.
    await page.act('take', [])
    expect(page.inside().step).toBe('preview')
    await page.act('close')
    expect([page.inside().busy, bag.inside().busy]).toEqual([false, false])
    page.close()
    bag.close()
  })
})

describe('the preview of a library', () => {
  const at = (name: string, tag = 'SNES') => ({ tag, id: 0, rom: `${name}.x`, name, hasArt: false, hasAbout: false })
  const gift = (name: string, tag?: string) => ({ game: at(name, tag), from: name, picture: new File([], 'a'), logo: false, about: 'x' })
  const empty: Plan = { shelves: [], twins: [], kept: [], absent: 0, leftPictures: 0, leftLists: 0, games: 5 }
  const show = (more: Partial<Plan>) => mountPage(LibraryPreview, routes, '/dashboard/tools', { plan: { ...empty, ...more } })

  it('takes every system unless told, and no game of another name unless told', async () => {
    const twin = gift('T')
    const page = await show({ shelves: [{ tag: 'SNES', name: 'S', gifts: [gift('A'), gift('B')] }, { tag: 'GBA', name: 'G', gifts: [gift('C', 'GBA')] }], twins: [twin] })
    const names = () => page.inside().chosen.map((one: { game: { name: string } }) => one.game.name)
    expect(names()).toEqual(['A', 'B', 'C'])
    await page.act('toggle', page.inside().without, 'SNES')
    await page.act('toggle', page.inside().same, page.props.plan ? (page.props.plan as Plan).twins[0] : twin)
    expect(names()).toEqual(['C', 'T'])
    page.close()
  })

  it('tells a library of other games from one that brings nothing more', async () => {
    expect([(await show({ absent: 5 })).inside(), (await show({ absent: 4 })).inside()].map(({ nothing, strangers }) => [nothing, strangers])).toEqual([[true, true], [true, false]])
  })

  it('says what is kept in both languages', async () => {
    const kept = (picture: string, about: string) => ({ game: at('A'), picture, about }) as Plan['kept'][number]
    const said = async (...all: Plan['kept']) => (await show({ kept: all })).inside().keptText
    expect(await said(kept('kept', 'kept'), kept('kept', 'added'))).toMatch(/^2 pictures and 1 description are already/)
    expect(await said(kept('kept', 'none'))).toMatch(/^1 picture is already/)
    i18n.global.locale.value = 'fr'
    expect(await said(kept('none', 'kept'))).toMatch(/^1 description est déjà/)
    expect(i18n.global.t('tools.library.pictures', 0)).toBe('0 image')
  })
})

describe('the end of a library', () => {
  const show = (props: object) => mountPage(LibraryProgress, routes, '/dashboard/tools', { step: 'done', tally: emptyTally(), total: 4, halt: null, stopping: false, ...props })

  it('names what did not go as the preview said', async () => {
    const page = await show({ tally: { ...emptyTally(), games: 1, keptPictures: 1, unread: 2, missing: 1 } })
    expect([page.inside().percent, page.inside().lines.length]).toEqual([25, 3])
    expect((await show({ step: 'stopped' })).inside().title).toBe(text.stoppedTitle)
    expect((await show({ step: 'stopped', halt: 'room' })).inside().title).toBe(text.partTitle)
  })

  it('has its words for every reason to end early', () => {
    for (const halt of ['lost', 'room', 'card', 'gone'] as const) expect(text[halt]).toBeTruthy()
  })
})

describe('the description on the page of a game', () => {
  it('is read, deleted, and says when it cannot be', async () => {
    const asked: string[] = []
    let status = 200
    vi.stubGlobal('fetch', vi.fn(async (url: string, init?: RequestInit) => {
      asked.push(`${init?.method ?? 'GET'} ${url}`)
      return Response.json(status === 200 ? { text: '<b>A hero.</b>' } : { error: 'card unavailable' }, { status })
    }))
    const page = await mountPage(GameAbout, routes, '/dashboard/tools', { game: { tag: 'GBA', id: 3, rom: 'A.gba' }, name: 'A & <b>B</b>' })
    expect(page.inside().text).toBe('<b>A hero.</b>')
    await page.act('onDelete')
    expect(asked).toEqual(['GET /api/games/GBA/3/about?rom=A.gba', 'DELETE /api/games/GBA/3/about?rom=A.gba'])
    expect(questions.pop()?.body).toBe('The description of A & <b>B</b> will be deleted from the console. The picture stays.')
    status = 500
    i18n.global.locale.value = 'fr'
    await page.act('onDelete')
    expect(questions.pop()?.body).toBe('La description de A & <b>B</b> sera effacée de la console. L\'image reste.')
    i18n.global.locale.value = 'en'
    await page.act('onDelete')
    expect(page.inside().error).toMatch(/^Failed to delete the description/)
    page.close()
  })
})
