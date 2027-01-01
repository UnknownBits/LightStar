import type { AccountStatus } from '@/api'
import type { BadgeTone } from '@/utils/ui'

/** 账户状态的中文文案。状态由服务端返回，前端只负责展示。 */
export const ACCOUNT_STATUS_LABELS: Record<AccountStatus, string> = {
  active: '启用',
  disabled: '禁用',
  unverified: '未验证',
}

export function accountStatusLabel(status?: AccountStatus | null): string {
  return status ? ACCOUNT_STATUS_LABELS[status] : '未知'
}

export function accountStatusTone(status?: AccountStatus | null): BadgeTone {
  if (status === 'active') return 'success'
  if (status === 'unverified') return 'warning'
  return 'danger'
}
