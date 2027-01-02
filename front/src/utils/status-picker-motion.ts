/**
 * 头像状态选择器的阻尼弹簧引擎与布局常量。
 * 与原始实现保持同一套参数：质量为 1 的弹簧 a = -k × (x - target) - c × v。
 */

import type { StatusPickerStatus } from '@/utils/ui'

export const STATUS_PICKER_STATUSES: readonly StatusPickerStatus[] = ['online', 'focus', 'dnd']

export const STATUS_PICKER_LABELS: Record<StatusPickerStatus, string> = {
  online: '在线',
  focus: '专注',
  dnd: '请勿打扰',
}

/** 首次测量前的标签宽度兜底值。 */
export const PICKER_LABEL_FALLBACK_WIDTHS: Record<StatusPickerStatus, number> = {
  online: 98,
  focus: 98,
  dnd: 138,
}

export const PICKER_LAYOUT = {
  /** 100% 默认尺寸对应的原始设计缩放：收起态与展开态分别按此基准折算。 */
  baseCollapsedScale: 0.55,
  baseExpandedScale: 0.65,
  /** 收起态的玻璃圆点直径。 */
  collapsedSize: 72,
  /** 收起态内部状态圆点的缩放比例：48px / 76px。 */
  collapsedDotScale: 48 / 76,
  /** 展开态玻璃胶囊宽高。 */
  expandedWidth: 266,
  expandedHeight: 94,
  orbSize: 76,
  orbPad: 9,
  orbGap: 10,
  /** 三个状态圆点在展开态胶囊内的 X 坐标。 */
  orbX: [9, 95, 181],
  /** 展开态圆点的 Y 坐标（垂直居中）。 */
  orbY: 9,
  /** 头像群组尺寸，以及选择器锚点在群组内的定位（未缩放像素）。 */
  clusterSize: 180,
  anchorLeft: 114,
  anchorTop: -6,
} as const

export const PICKER_SPRINGS = {
  open: { stiffness: 320, damping: 24 },
  collapsedScale: { stiffness: 420, damping: 24 },
  orbHover: { stiffness: 460, damping: 24 },
  tipOpacity: { stiffness: 320, damping: 28 },
  tipY: { stiffness: 320, damping: 26 },
  tipX: { stiffness: 340, damping: 26 },
  tipW: { stiffness: 340, damping: 26 },
} as const

export interface SpringState {
  val: number
  target: number
  vel: number
  k: number
  c: number
}

export function createSpring(initial: number, stiffness: number, damping: number): SpringState {
  return { val: initial, target: initial, vel: 0, k: stiffness, c: damping }
}

/** 立即把弹簧落到目标值（用于减少动态效果）。 */
export function snapSpring(spring: SpringState): void {
  spring.val = spring.target
  spring.vel = 0
}

/**
 * 积分一步弹簧，返回是否仍在运动。
 * reducedMotion 为 true 时直接落到目标值并停止。
 */
export function stepSpring(spring: SpringState, dt: number, reducedMotion: boolean): boolean {
  if (reducedMotion) {
    snapSpring(spring)
    return false
  }
  const accel = -spring.k * (spring.val - spring.target) - spring.c * spring.vel
  spring.vel += accel * dt
  spring.val += spring.vel * dt
  if (Math.abs(spring.val - spring.target) < 0.002 && Math.abs(spring.vel) < 0.01) {
    snapSpring(spring)
    return false
  }
  return true
}

export function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value))
}
