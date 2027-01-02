/**
 * 分享邀请面板的阻尼弹簧与动效时间轴。
 * 质量为 1 的弹簧：a = -k × (x - target) - c × v，从静止出发积分得到缓动曲线。
 */

export type MotionEase = (progress: number) => number

export interface SpringConfig {
  stiffness: number
  damping: number
  duration: number
  delay?: number
}

export const SHARE_MOTION = {
  open: {
    width: { stiffness: 306.25, damping: 28, duration: 0.7, delay: 0 },
    height: { stiffness: 196, damping: 18.34, duration: 0.86, delay: 0.057 },
  },
  close: {
    height: { stiffness: 600.25, damping: 43.365, duration: 0.62, delay: 0 },
    width: { stiffness: 400, damping: 33, duration: 0.64, delay: 0.07 },
  },
  resize: { stiffness: 320, damping: 30, duration: 0.48 },
  reveal: { stiffness: 280, damping: 24, duration: 0.5, delay: 0.13, stagger: 0.035 },
  chip: { stiffness: 360, damping: 24, duration: 0.42 },
  transfer: { stiffness: 300, damping: 24, duration: 0.6 },
  member: { stiffness: 300, damping: 24, duration: 0.54, delay: 0.2 },
} satisfies Record<string, unknown>

/** 根据弹簧参数生成 0→1 的归一化缓动函数。 */
export function springEase(stiffness: number, damping: number, duration: number): MotionEase {
  const omega = Math.sqrt(stiffness)
  const zeta = damping / (2 * omega)
  const at = (time: number): number => {
    if (zeta < 1 - 1e-6) {
      const wd = omega * Math.sqrt(1 - zeta * zeta)
      const decay = Math.exp(-zeta * omega * time)
      const ratio = (zeta * omega) / wd
      return 1 - decay * (Math.cos(wd * time) + ratio * Math.sin(wd * time))
    }
    if (zeta <= 1 + 1e-6) {
      return 1 - Math.exp(-omega * time) * (1 + omega * time)
    }
    const root = Math.sqrt(zeta * zeta - 1)
    const r1 = -omega * (zeta - root)
    const r2 = -omega * (zeta + root)
    return 1 - (r2 * Math.exp(r1 * time) - r1 * Math.exp(r2 * time)) / (r2 - r1)
  }
  const end = at(duration)
  return (progress: number) => {
    if (progress <= 0) return 0
    if (progress >= 1) return 1
    return at(progress * duration) / end
  }
}

/** 按弹簧参数创建缓动函数。 */
export function spring(config: SpringConfig): MotionEase {
  return springEase(config.stiffness, config.damping, config.duration)
}

/** 线性插值。 */
export function lerp(from: number, to: number, progress: number): number {
  return from + (to - from) * progress
}

export interface MotionTrack {
  delay?: number
  duration: number
  ease?: MotionEase
  apply: (progress: number) => void
  onStart?: () => void
  onComplete?: () => void
}

/**
 * 播放一组同时开始、各自可带延迟的动效轨道；返回取消函数。
 * 取消后已写入的内联样式保持不变，便于从当前值继续反向动画。
 */
export function runMotion(tracks: MotionTrack[], done?: () => void): () => void {
  const finishAll = () => {
    tracks.forEach((track) => {
      track.onStart?.()
      track.apply(1)
      track.onComplete?.()
    })
    done?.()
    return () => {}
  }

  if (typeof window === 'undefined' || typeof requestAnimationFrame !== 'function') {
    return finishAll()
  }

  const total = Math.max(0, ...tracks.map((track) => (track.delay ?? 0) + track.duration))
  if (total <= 0) return finishAll()

  let cancelled = false
  let frame = 0
  const started = new Set<MotionTrack>()
  const completed = new Set<MotionTrack>()
  const begunAt = performance.now()

  const tick = (now: number) => {
    if (cancelled) return
    const elapsed = (now - begunAt) / 1000
    for (const track of tracks) {
      const delay = track.delay ?? 0
      if (elapsed < delay) continue
      if (!started.has(track)) {
        started.add(track)
        track.onStart?.()
      }
      const raw = track.duration <= 0 ? 1 : Math.min(1, (elapsed - delay) / track.duration)
      track.apply(track.ease ? track.ease(raw) : raw)
      if (raw >= 1 && !completed.has(track)) {
        completed.add(track)
        track.onComplete?.()
      }
    }
    if (elapsed >= total) {
      done?.()
      return
    }
    frame = requestAnimationFrame(tick)
  }

  frame = requestAnimationFrame(tick)
  return () => {
    cancelled = true
    cancelAnimationFrame(frame)
  }
}
