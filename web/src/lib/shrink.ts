/** The size of a picture of `w` by `h` once no side is over `most`, its shape kept. */
export function fitted(w: number, h: number, most: number): [number, number] {
  const scale = Math.min(1, most / Math.max(w, h))
  return [Math.max(1, Math.round(w * scale)), Math.max(1, Math.round(h * scale))]
}

/** Any picture the browser reads, drawn again as a PNG no bigger than `most`. Fails for what is no picture. */
export async function shrunk(file: Blob, most: number): Promise<Blob> {
  const picture = await createImageBitmap(file)
  try {
    const [w, h] = fitted(picture.width, picture.height, most)
    const canvas = document.createElement('canvas')
    canvas.width = w
    canvas.height = h
    const pen = canvas.getContext('2d')
    if (!pen) throw new Error('no canvas')
    pen.imageSmoothingQuality = 'high'
    pen.drawImage(picture, 0, 0, w, h)
    return await new Promise((resolve, reject) => canvas.toBlob((png) => (png ? resolve(png) : reject(new Error('no png'))), 'image/png'))
  } finally {
    picture.close()
  }
}
