import { UploadError } from '@/api/upload'
import { i18n } from '@/i18n'
import { formatSize } from '@/lib/format'

/** What went wrong with an upload, in words. `failed` names the upload that failed. */
export function uploadErrorText(e: unknown, failed: string): string {
  const { t } = i18n.global
  if (!(e instanceof UploadError)) return failed
  if (e.kind === 'lost') return t('upload.lost')
  if (e.kind === 'space') {
    return e.need ? t('upload.noRoom', { need: formatSize(e.need), free: formatSize(e.free) || '0 B' }) : t('upload.full')
  }
  return e.message ? `${failed}: ${e.message}` : failed
}
