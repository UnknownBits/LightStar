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
