import { buildPath, request } from '@/api/client'
import { accepted } from '@/api/refusal'

export interface CollectionSummary {
  name: string
  cover: string | null
  count: number
}

export interface CollectionDetail extends CollectionSummary {
  games: { name: string; system: string }[]
}

export const COVER_BYTES_MAX = 4 * 1024 * 1024

export async function listCollections(): Promise<CollectionSummary[]> {
  const response = await accepted(await request(buildPath('collections')))
  return (await response.json()).collections
}

export async function getCollection(name: string, signal: AbortSignal): Promise<CollectionDetail> {
  const response = await accepted(await request(buildPath('collections', name), { signal }, true))
  return response.json()
}

export async function renameCollection(from: string, name: string): Promise<{ name: string }> {
  const response = await accepted(await request(buildPath('collections', from), {
    method: 'PATCH',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ name }),
  }))
  return response.json()
}

export async function deleteCollection(name: string): Promise<void> {
  await accepted(await request(buildPath('collections', name), { method: 'DELETE' }))
}

export async function changeCollectionCover(name: string, image?: File): Promise<CollectionDetail> {
  const response = await accepted(await request(buildPath('collections', name, 'cover'), image
    ? { method: 'POST', headers: { 'Content-Type': 'image/png' }, body: image }
    : { method: 'DELETE' }))
  return response.json()
}
