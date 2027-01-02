import type { BadgeTone } from '@/utils/ui'

/** 审计事件筛选项；第一项为空值，表示不筛选事件。 */
export const AUDIT_EVENT_OPTIONS: Array<{ value: string; label: string }> = [
  { value: '', label: '全部事件' },
  { value: 'passkey_registered', label: '通行密钥注册' },
  { value: 'passkey_deleted', label: '通行密钥删除' },
  { value: 'passkey_counter_regression', label: '通行密钥计数器回退' },
  { value: 'account_status_changed', label: '账户状态变更' },
  { value: 'email_verified', label: '邮箱已验证' },
  { value: 'email_changed', label: '邮箱已变更' },
  { value: 'authorization_updated', label: '角色与权限变更' },
  { value: 'authorization_overrides_cleared', label: '清除个人权限覆盖' },
  { value: 'post_moderated', label: '帖子版务操作' },
  { value: 'post_deleted', label: '帖子删除' },
  { value: 'post_comment_moderated', label: '评论版务操作' },
  { value: 'post_category_managed', label: '帖子板块变更' },
  { value: 'oauth_settings_updated', label: '第三方登录配置变更' },
]

const AUDIT_EVENT_LABELS: Record<string, string> = Object.fromEntries(
  AUDIT_EVENT_OPTIONS.filter((option) => option.value).map((option) => [
    option.value,
    option.label,
  ]),
)

export function auditEventLabel(event: string): string {
  return AUDIT_EVENT_LABELS[event] ?? event
}

export function auditEventTone(event: string): BadgeTone {
  if (event === 'passkey_counter_regression') return 'danger'
  if (event === 'passkey_registered' || event === 'email_verified') return 'success'
  if (
    event === 'passkey_deleted' ||
    event === 'account_status_changed' ||
    event === 'email_changed' ||
    event === 'authorization_updated' ||
    event === 'authorization_overrides_cleared' ||
    event === 'post_deleted' ||
    event === 'oauth_settings_updated'
  ) {
    return 'warning'
  }
  return 'neutral'
}
