import type { PostStatus } from '@/api'
import type { BadgeTone } from '@/utils/ui'

export const POST_STATUS_LABELS: Record<PostStatus, string> = {
  published: '已发布',
  hidden: '已隐藏',
  deleted: '已删除',
}

export function postStatusLabel(status: string): string {
  return POST_STATUS_LABELS[status as PostStatus] ?? status
}

export function postStatusTone(status: string): BadgeTone {
  if (status === 'published') return 'success'
  if (status === 'hidden') return 'warning'
  if (status === 'deleted') return 'danger'
  return 'neutral'
}

export function formatPostTime(value?: string | null): string {
  return value ? new Date(value).toLocaleString() : '—'
}
