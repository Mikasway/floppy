import { mkdirSync, writeFileSync } from 'node:fs'
import { crc32 as nodeCrc } from 'node:zlib'
import { describe, expect, it } from 'vitest'
import { find } from '@/lib/oldCard/find'
import { pack } from '@/lib/oldCard/pack'
import { crc32, zip } from '@/lib/zip'

const text = (s: string) => new TextEncoder().encode(s)

/** The files of an archive, read by its list as the console does. */
async function unzip(blob: Blob): Promise<Record<string, Uint8Array>> {
  const all = new Uint8Array(await blob.arrayBuffer())
  const view = new DataView(all.buffer)
  const end = all.length - 22
  expect(view.getUint32(end, true)).toBe(0x06054b50)
  let at = view.getUint32(end + 16, true)
  // The list is right before the end: the console takes no other form.
  expect(at + view.getUint32(end + 12, true)).toBe(end)
  const out: Record<string, Uint8Array> = {}
  for (let i = 0; i < view.getUint16(end + 10, true); i++) {
    const [size, name, file] = [view.getUint32(at + 24, true), view.getUint16(at + 28, true), view.getUint32(at + 42, true)]
    const path = new TextDecoder().decode(all.subarray(at + 46, at + 46 + name))
    expect(view.getUint32(file, true)).toBe(0x04034b50)
    out[path] = all.slice(file + 30 + name, file + 30 + name + size)
    expect(view.getUint32(at + 16, true)).toBe(nodeCrc(out[path]!))
    at += 46 + name
  }
  return out
}

const said = async (blob: Blob) => Object.fromEntries(Object.entries(await unzip(blob)).map(([k, v]) => [k, new TextDecoder().decode(v)]))

const bagOf = (files: Record<string, string | Uint8Array<ArrayBuffer>>) => {
  const bytes = (path: string) => (typeof files[path] === 'string' ? text(files[path]) : files[path]!)
  const found = find(Object.keys(files).map((path) => ({ path, size: bytes(path).length })))
  return pack(found, async (path) => bytes(path).slice().buffer)
}

describe('zip', () => {
  it('has the checksums of everyone', () => {
    const data = Uint8Array.from({ length: 1000 }, (_, i) => (i * 7) & 255)
    for (const some of [new Uint8Array(0), text('123456789'), data]) expect(crc32(some)).toBe(nodeCrc(some))
  })

  it('gives back every file, accents and empty ones too', async () => {
    expect(await said(zip([{ name: 'a/Pokémon é.sav', data: text('één') }, { name: 'b', data: text('') }]))).toEqual({ 'a/Pokémon é.sav': 'één', b: '' })
    expect(await said(zip([]))).toEqual({})
  })
})

describe('the bag made of an old card', () => {
  it('has its saves, the lists its consoles make, and how much was left', async () => {
    const xml = '<gameList><game><path>./A.gba</path><favorite>true</favorite><lastplayed>20240101T000000</lastplayed></game></gameList>'
    expect(await said(await bagOf({ 'E:/gba/A.sav': 'save', 'E:/gba/A.rtc': 'clock', 'E:/gba/gamelist.xml': xml }))).toEqual({
      'floppy-bag.json': '{"format":1,"skipped":1}',
      'Config/favorites.txt': 'gba/A\n',
      'Config/recents.txt': 'gba/A\n',
      'Saves/GBA/A.sav': 'save',
    })
  })

  it('takes the lists of a Floppy as they are, and leaves one the console would refuse', async () => {
    const ansi = Uint8Array.of(0x67, 0x62, 0x2f, 0xe9, 10)
    const utf16 = Uint8Array.of(0xff, 0xfe, 0x67, 0x67)
    const files = await unzip(await bagOf({ 'E:/Saves/GB/A.sav': 's', 'E:/Games/GB/A.gb': 'g', 'E:/Config/favorites.txt': ansi, 'E:/Config/finished.txt': utf16 }))
    expect(files['Config/favorites.txt']).toEqual(ansi)
    expect(Object.keys(files)).not.toContain('Config/finished.txt')
    expect(new TextDecoder().decode(files['floppy-bag.json'])).toBe('{"format":1,"skipped":1}')
  })

  it('holds a list to what the console joins', async () => {
    const long = Array.from({ length: 5200 }, (_, i) => `gb/${i}\n`).join('')
    const files = await said(await bagOf({ 'E:/Saves/GB/A.sav': 's', 'E:/Config/favorites.txt': long }))
    expect(files['Config/favorites.txt']!.split('\n').length - 1).toBe(5000)
  })

  it('has every status and play time of a Floppy, and leaves those the console would refuse', async () => {
    const long = Array.from({ length: 5200 }, (_, i) => `60 1750000000 gb/${i}\n`).join('')
    const card = { 'E:/Saves/GB/A.sav': 's', 'E:/Config/played.txt': long, 'E:/Config/status.txt': 'try gb/A\n' }
    const files = await said(await bagOf(card))
    expect([files['Config/played.txt'], files['Config/status.txt']]).toEqual([long, 'try gb/A\n'])
    const bad = Uint8Array.of(0xff, 0xfe, 0x67, 0x67)
    expect(await said(await bagOf({ ...card, 'E:/Config/played.txt': bad, 'E:/Config/status.txt': bad }))).toEqual({
      'floppy-bag.json': '{"format":1,"skipped":2}', 'Saves/GB/A.sav': 's',
    })
  })

  it('stops when the card is taken out', async () => {
    const found = find([{ path: 'E:/gba/A.sav', size: 1 }])
    await expect(pack(found, () => Promise.reject(new DOMException('gone', 'NotFoundError')))).rejects.toThrow('gone')
  })

  // Read by the console's own check: `OLD_CARD_BAG=<file> bun run test`, then the test of Rust.
  it.runIf(process.env.OLD_CARD_BAG)('is written down for the console to check', async () => {
    const xml = '<game><path>./Émeraude.gba</path><favorite>true</favorite><lastplayed>20240101T000000</lastplayed></game>'
    const bag = await bagOf({ 'E:/roms/gba/Émeraude.srm': 'save', 'E:/PSP/SAVEDATA/ULUS1/DATA.BIN': 'psp', 'E:/roms/gba/gamelist.xml': xml, 'E:/nds/B.dsv': 'left' })
    mkdirSync(process.env.OLD_CARD_BAG!.replace(/[^\\/]*$/, ''), { recursive: true })
    writeFileSync(process.env.OLD_CARD_BAG!, new Uint8Array(await bag.arrayBuffer()))
  })
})
