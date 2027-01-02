/** 共享组件的语义色调，对应 `UBadge` 的 tone 等属性。 */
export type BadgeTone = 'accent' | 'success' | 'warning' | 'danger' | 'neutral'

/** 悬浮菜单的单个操作项。 */
export interface FloatingMenuItem {
  value: string
  label: string
  icon?: string
  disabled?: boolean
  danger?: boolean
}

/** 分享邀请面板的语言。 */
export type ShareInviteLocale = 'en' | 'zh'

/** 分享邀请面板的成员权限。 */
export type ShareInviteRole = 'Owner' | 'Editor' | 'Viewer'

/** 分享邀请面板的成员头像配色。 */
export type ShareInviteTone = 'sand' | 'sage' | 'lilac' | 'wheat' | 'extra'

/** 头像状态选择器的状态。 */
export type StatusPickerStatus = 'online' | 'focus' | 'dnd'

/** 分享邀请面板中的成员信息。 */
export interface ShareInviteMember {
  name: string
  initials: string
  role: ShareInviteRole
  tone?: ShareInviteTone
  email?: string
}
