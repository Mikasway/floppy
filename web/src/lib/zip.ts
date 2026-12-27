export interface ZipEntry {
  /** Its path in the archive, with `/`. */
  name: string
  data: Uint8Array<ArrayBuffer>
}

const TABLE = Uint32Array.from({ length: 256 }, (_, n) => {
  for (let bit = 0; bit < 8; bit++) n = n & 1 ? (n >>> 1) ^ 0xedb88320 : n >>> 1
  return n
})

export function crc32(data: Uint8Array): number {
  let crc = 0xffffffff
  for (const byte of data) crc = TABLE[(crc ^ byte) & 0xff]! ^ (crc >>> 8)
  return (crc ^ 0xffffffff) >>> 0
}

/** Numbers one after the other, the lowest byte first: `[value, how many bytes]`. */
function packed(...fields: [number, 2 | 4][]): Uint8Array<ArrayBuffer> {
  const view = new DataView(new ArrayBuffer(fields.reduce((sum, [, size]) => sum + size, 0)))
  let at = 0
  for (const [value, size] of fields) {
    if (size === 2) view.setUint16(at, value, true)
    else view.setUint32(at, value, true)
    at += size
  }
  return new Uint8Array(view.buffer)
}

const VERSION = 20
/** The names are in UTF-8. */
const UTF8 = 0x0800
/** The first of January 1980: the console never reads the date. */
const DATE = 0x21

/**
 * A plain archive: nothing compressed, no comment, no second end record. It is the only form the
 * console takes, and is enough up to 65,535 files and 4 GB: a bag is held to less.
 */
export function zip(entries: ZipEntry[]): Blob {
  const files: Uint8Array<ArrayBuffer>[] = []
  const list: Uint8Array<ArrayBuffer>[] = []
  let at = 0
  for (const { name, data } of entries) {
    const path = new TextEncoder().encode(name)
    // Method, time, date, checksum, both sizes, the name, no extra field.
    const said: [number, 2 | 4][] = [[UTF8, 2], [0, 2], [0, 2], [DATE, 2], [crc32(data), 4], [data.length, 4], [data.length, 4], [path.length, 2], [0, 2]]
    files.push(packed([0x04034b50, 4], [VERSION, 2], ...said), path, data)
    // No comment, first disk, no attributes, and where the file starts.
    list.push(packed([0x02014b50, 4], [VERSION, 2], [VERSION, 2], ...said, [0, 2], [0, 2], [0, 2], [0, 4], [at, 4]), path)
    at += 30 + path.length + data.length
  }
  const size = list.reduce((sum, part) => sum + part.length, 0)
  const end = packed([0x06054b50, 4], [0, 2], [0, 2], [entries.length, 2], [entries.length, 2], [size, 4], [at, 4], [0, 2])
  return new Blob([...files, ...list, end], { type: 'application/zip' })
}
