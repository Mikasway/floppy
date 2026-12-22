import { ConsoleRefusal } from '@/api/refusal'
import { UploadError } from '@/api/upload'
import { i18n } from '@/i18n'
import { consoleReason } from '@/lib/consoleReason'
import { formatRoom, formatSize } from '@/lib/format'

/** True when the console no longer answers. */
export function isLost(e: unknown): boolean {
  return e instanceof UploadError && e.kind === 'lost'
}

/** What went wrong with an upload or another change on the card, in words. `failed` names what failed. */
export function uploadErrorText(e: unknown, failed: string): string {
  const { t } = i18n.global
  if (e instanceof ConsoleRefusal) return refused(failed, e.message)
  if (e instanceof Error && e.message === 'ConnectionError') return refusedFor(failed, t('upload.unreachable'))
  if (!(e instanceof UploadError)) return failed
  if (e.kind === 'lost') return t('upload.lost')
  if (e.kind === 'cut') return t('upload.cut')
  if (e.kind === 'interrupted') return t('upload.interrupted')
  if (e.kind === 'tooBig') return t('upload.tooBig')
  if (e.kind === 'wrongType') return t('upload.wrongType', { types: e.message })
  if (e.kind === 'busy') return t('upload.busy')
  if (e.kind === 'unreadable') return t('upload.unreadable', { name: e.message })
  if (e.kind === 'space') {
    return e.need ? t('upload.noRoom', { need: formatSize(e.need), free: formatRoom(e.free) }) : t('upload.full')
  }
  return refused(failed, e.message)
}

function refused(failed: string, said: string): string {
  const reason = consoleReason(said)
  return reason ? refusedFor(failed, reason) : failed
}

function refusedFor(failed: string, reason: string): string {
  return i18n.global.t('upload.refused', { failed, reason })
}
