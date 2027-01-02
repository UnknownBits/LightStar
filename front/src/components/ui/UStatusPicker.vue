<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch, type CSSProperties } from 'vue'
import avatarUrl from '@/assets/status-picker-avatar.png'
import UAvatar from '@/components/ui/UAvatar.vue'
import { createNamespace } from '@/utils/com-factory'
import {
  PICKER_LABEL_FALLBACK_WIDTHS,
  PICKER_LAYOUT,
  PICKER_SPRINGS,
  STATUS_PICKER_LABELS,
  STATUS_PICKER_STATUSES,
  clamp,
  createSpring,
  snapSpring,
  stepSpring,
  type SpringState,
} from '@/utils/status-picker-motion'
import type { StatusPickerStatus } from '@/utils/ui'

type TooltipLayerState = 'entering' | 'visible' | 'exiting'

interface TooltipLayer {
  id: number
  label: string
  state: TooltipLayerState
}

const props = withDefaults(
  defineProps<{
    /** 当前头像状态；外部更新不会触发 statusChange。 */
    status?: StatusPickerStatus
    /** 展开或收起状态选项。 */
    open?: boolean
    /** 场景的建议高度（px），内容较多时布局会相应延展。 */
    height?: number
    /** 收起态缩放倍率（1 = 当前默认尺寸，即 100%）。 */
    scale?: number
    /** 展开态玻璃气泡（含提示气泡）的缩放倍率（1 = 当前默认展开尺寸）；不影响头像尺寸。 */
    expandedScale?: number
    /** 覆盖系统的减少动态效果偏好；仍保留完整交互状态。 */
    reducedMotion?: boolean
  }>(),
  {
    status: 'online',
    open: false,
    height: 540,
    scale: 1,
    expandedScale: 1,
    reducedMotion: undefined,
  },
)

const emit = defineEmits<{
  'update:status': [status: StatusPickerStatus]
  'update:open': [open: boolean]
  /** 用户选中不同状态时触发。 */
  statusChange: [status: StatusPickerStatus]
}>()

const bem = createNamespace('status-picker')

const clusterRef = ref<HTMLElement | null>(null)
const anchorRef = ref<HTMLElement | null>(null)
const shellRef = ref<HTMLElement | null>(null)
const triggerRef = ref<HTMLButtonElement | null>(null)
const tooltipRef = ref<HTMLElement | null>(null)
const measurerRef = ref<HTMLSpanElement | null>(null)

const isOpen = ref(false)
const currentStatus = ref<StatusPickerStatus>(props.status)
const tooltipVisible = ref(false)
const layers = ref<TooltipLayer[]>([])
const systemReducedMotion = ref(false)

const reducedMotion = computed(() => props.reducedMotion ?? systemReducedMotion.value)
const collapsedScale = computed(
  () => clamp(props.scale, 0.4, 2) * PICKER_LAYOUT.baseCollapsedScale,
)
const expandedScale = computed(() =>
  Math.max(
    collapsedScale.value,
    clamp(props.expandedScale, 0.4, 2) * PICKER_LAYOUT.baseExpandedScale,
  ),
)
const rootClass = computed(() => bem(undefined, { 'reduced-motion': reducedMotion.value }))
const stageStyle = computed(
  () => ({ '--picker-height': `${props.height}px` }) as CSSProperties,
)
const triggerLabel = computed(
  () => `切换状态（当前：${STATUS_PICKER_LABELS[currentStatus.value]}）`,
)

/* ------------------------------ 弹簧与常量 ------------------------------ */

const labelWidths: Record<StatusPickerStatus, number> = { ...PICKER_LABEL_FALLBACK_WIDTHS }

const spOpen = createSpring(0, PICKER_SPRINGS.open.stiffness, PICKER_SPRINGS.open.damping)
const spCollapsedScale = createSpring(
  1,
  PICKER_SPRINGS.collapsedScale.stiffness,
  PICKER_SPRINGS.collapsedScale.damping,
)
const orbHoverSprings = STATUS_PICKER_STATUSES.map(() =>
  createSpring(1, PICKER_SPRINGS.orbHover.stiffness, PICKER_SPRINGS.orbHover.damping),
)
const spTipOpacity = createSpring(
  0,
  PICKER_SPRINGS.tipOpacity.stiffness,
  PICKER_SPRINGS.tipOpacity.damping,
)
const spTipY = createSpring(8, PICKER_SPRINGS.tipY.stiffness, PICKER_SPRINGS.tipY.damping)
const spTipX = createSpring(
  PICKER_LAYOUT.expandedWidth / 2,
  PICKER_SPRINGS.tipX.stiffness,
  PICKER_SPRINGS.tipX.damping,
)
const spTipW = createSpring(
  labelWidths.focus,
  PICKER_SPRINGS.tipW.stiffness,
  PICKER_SPRINGS.tipW.damping,
)

function allSprings(): SpringState[] {
  return [
    spOpen,
    spCollapsedScale,
    ...orbHoverSprings,
    spTipOpacity,
    spTipY,
    spTipX,
    spTipW,
  ]
}

/** 缓存的状态圆点 / 图标 / 高光节点，随组件挂载一次性建立。 */
let orbEls: HTMLButtonElement[] = []
let orbSvgs: Array<SVGSVGElement | null> = []
let orbSheens: Array<HTMLElement | null> = []

let rafId: number | null = null
let lastTime = 0
let displayedTooltipLabel: string | null = null
let layerSeq = 0
let sheenTimer: number | undefined
let disposed = false
const layerTimers = new Set<number>()
let mediaQuery: MediaQueryList | undefined

/* ------------------------------ 尺寸与标签 ------------------------------ */

function measureLabelWidth(key: StatusPickerStatus): number {
  const measurer = measurerRef.value
  let measured = 0
  if (measurer) {
    measurer.textContent = STATUS_PICKER_LABELS[key]
    measured = Math.ceil(measurer.getBoundingClientRect().width)
  }
  const width = Math.max(measured + 10, key === 'dnd' ? 120 : 84)
  labelWidths[key] = width
  return width
}

function measureAllLabels() {
  STATUS_PICKER_STATUSES.forEach((key) => measureLabelWidth(key))
}

function getResponsiveScale(): number {
  const vw = typeof window === 'undefined' ? 800 : window.innerWidth
  return vw < 480 ? Math.max(0.58, (vw - 48) / 440) : 1
}

/* ------------------------------ 提示气泡 ------------------------------ */

function setTooltipText(label: string) {
  if (!label || displayedTooltipLabel === label) return
  displayedTooltipLabel = label

  const outgoing = layers.value.filter((layer) => layer.state !== 'exiting')
  for (const layer of layers.value) layer.state = 'exiting'
  for (const layer of outgoing) {
    const timer = window.setTimeout(() => {
      layerTimers.delete(timer)
      layers.value = layers.value.filter((item) => item.id !== layer.id)
    }, 250)
    layerTimers.add(timer)
  }

  const id = ++layerSeq
  layers.value = [...layers.value, { id, label, state: 'entering' }]
  requestAnimationFrame(() => {
    const layer = layers.value.find((item) => item.id === id)
    if (layer) layer.state = 'visible'
  })
}

function updateTooltipTarget(statusKey: StatusPickerStatus | null) {
  if (!isOpen.value || !statusKey) {
    spTipOpacity.target = 0
    spTipY.target = 8
    tooltipVisible.value = false
    ensureLoop()
    return
  }

  const idx = STATUS_PICKER_STATUSES.indexOf(statusKey)
  const orbX = PICKER_LAYOUT.orbX[idx] ?? 0
  const orbCenterX = orbX + PICKER_LAYOUT.orbSize / 2
  const targetW = measureLabelWidth(statusKey)
  const blendedCenter =
    orbCenterX * 0.65 + (PICKER_LAYOUT.expandedWidth / 2) * 0.35
  const clampedCenter = Math.max(
    targetW / 2 + 2,
    Math.min(PICKER_LAYOUT.expandedWidth - targetW / 2 - 2, blendedCenter),
  )

  if (spTipOpacity.val < 0.05) {
    spTipX.val = clampedCenter
    spTipX.vel = 0
    spTipW.val = targetW
    spTipW.vel = 0
  }

  spTipX.target = clampedCenter
  spTipW.target = targetW
  spTipOpacity.target = 1
  spTipY.target = 0
  tooltipVisible.value = true
  setTooltipText(STATUS_PICKER_LABELS[statusKey])
  ensureLoop()
}

/* ------------------------------ 选择高光 ------------------------------ */

function triggerSheen(statusKey: StatusPickerStatus) {
  const idx = STATUS_PICKER_STATUSES.indexOf(statusKey)
  const sheen = orbSheens[idx]
  if (!sheen) return
  sheen.classList.remove('is-sweeping')
  void sheen.offsetWidth
  sheen.classList.add('is-sweeping')
}

/* ------------------------------ 展开与收起 ------------------------------ */

function openPicker(notify = true) {
  if (isOpen.value) return
  isOpen.value = true
  if (notify) emit('update:open', true)
  spOpen.target = 1
  spCollapsedScale.target = 1
  ensureLoop()
}

function closePicker(selectedKey: StatusPickerStatus | null, notify = true) {
  if (!isOpen.value) return
  const previous = currentStatus.value
  if (selectedKey && selectedKey !== previous) {
    currentStatus.value = selectedKey
    emit('update:status', selectedKey)
    emit('statusChange', selectedKey)
  }
  isOpen.value = false
  for (const spring of orbHoverSprings) spring.target = 1
  updateTooltipTarget(null)
  spOpen.target = 0
  if (notify) emit('update:open', false)
  if (sheenTimer !== undefined) {
    window.clearTimeout(sheenTimer)
    sheenTimer = undefined
  }
  ensureLoop()

  if (selectedKey) {
    // 圆点落入玻璃环时触发斜向白色高光扫过
    sheenTimer = window.setTimeout(() => {
      sheenTimer = undefined
      if (!isOpen.value) triggerSheen(currentStatus.value)
    }, 180)
  }
}

/* ------------------------------ 逐帧渲染 ------------------------------ */

function renderFrame() {
  const p = spOpen.val
  const clampedP = clamp(p, 0, 1)
  const speed = Math.abs(spOpen.vel)
  const motionBlur = Math.min(4.8, speed * 0.85)
  // 形变快速中段出现轻微半透明交叠，对应原始参考帧
  const morphAlphaDip = Math.min(0.18, speed * 0.032)
  // 头像始终固定在原位、按收起态倍率显示；展开时由锚点单独向右撑开玻璃气泡
  const respScale = getResponsiveScale() * collapsedScale.value

  if (clusterRef.value) {
    clusterRef.value.style.transform = `translate3d(0, 0, 0) scale(${respScale.toFixed(4)})`
  }

  if (anchorRef.value) {
    // 锚点以左上角为原点缩放，气泡自头像右上肩部向右展开
    const baseX = PICKER_LAYOUT.anchorLeft - PICKER_LAYOUT.clusterSize / 2
    const baseY = PICKER_LAYOUT.anchorTop - PICKER_LAYOUT.clusterSize / 2
    const anchorScale = 1 + (expandedScale.value / collapsedScale.value - 1) * p
    const anchorShiftX = (anchorScale - 1) * baseX + anchorScale * 8 * p
    const anchorShiftY = (anchorScale - 1) * baseY + anchorScale * -36 * p
    anchorRef.value.style.transform = `translate3d(${anchorShiftX.toFixed(2)}px, ${anchorShiftY.toFixed(2)}px, 0) scale(${anchorScale.toFixed(4)})`
  }

  const shell = shellRef.value
  if (shell) {
    const shellW = PICKER_LAYOUT.collapsedSize + (PICKER_LAYOUT.expandedWidth - PICKER_LAYOUT.collapsedSize) * p
    const shellH = PICKER_LAYOUT.collapsedSize + (PICKER_LAYOUT.expandedHeight - PICKER_LAYOUT.collapsedSize) * p
    const collapsedScale = 1 + (spCollapsedScale.val - 1) * (1 - clampedP)
    shell.style.width = `${Math.max(PICKER_LAYOUT.collapsedSize * 0.92, shellW).toFixed(2)}px`
    shell.style.height = `${Math.max(PICKER_LAYOUT.collapsedSize * 0.92, shellH).toFixed(2)}px`
    shell.style.transform = `scale(${collapsedScale.toFixed(4)})`
  }

  // 收缩态圆点居中于 72px 玻璃圆内：(72 - 76) / 2 = -2px
  const collapsedOffset = (PICKER_LAYOUT.collapsedSize - PICKER_LAYOUT.orbSize) / 2
  const collapsedLeft = collapsedOffset
  const collapsedTop = collapsedOffset

  orbEls.forEach((orb, idx) => {
    const key = STATUS_PICKER_STATUSES[idx]
    if (!key) return
    const isCurrent = key === currentStatus.value
    const hoverSpring = orbHoverSprings[idx]
    const hoverScale = hoverSpring ? hoverSpring.val : 1

    const x = collapsedLeft + ((PICKER_LAYOUT.orbX[idx] ?? PICKER_LAYOUT.orbPad) - collapsedLeft) * p
    const y = collapsedTop + (PICKER_LAYOUT.orbY - collapsedTop) * p
    const baseScale = PICKER_LAYOUT.collapsedDotScale + (1 - PICKER_LAYOUT.collapsedDotScale) * p
    const finalScale = Math.max(0.2, baseScale * (1 + (hoverScale - 1) * clampedP))

    const rawOpacity = isCurrent ? 1 : clamp((clampedP - 0.04) * 1.45, 0, 1)
    const orbOpacity = Math.max(0, rawOpacity - (rawOpacity > 0.2 ? morphAlphaDip : 0))

    orb.style.zIndex = isCurrent ? '3' : '2'
    orb.style.opacity = orbOpacity.toFixed(3)
    orb.style.transform = `translate3d(${x.toFixed(2)}px, ${y.toFixed(2)}px, 0) scale(${finalScale.toFixed(4)})`
    orb.style.filter = motionBlur > 0.12 ? `blur(${motionBlur.toFixed(2)}px)` : 'none'

    const iconP = clamp((clampedP - 0.25) / 0.65, 0, 1)
    const svg = orbSvgs[idx]
    if (svg) {
      svg.style.opacity = iconP.toFixed(3)
      svg.style.transform = `scale(${(0.55 + 0.45 * iconP).toFixed(3)})`
    }
  })

  const tooltip = tooltipRef.value
  if (tooltip) {
    const tipOp = clamp(spTipOpacity.val, 0, 1)
    const tipW = Math.max(60, spTipW.val)
    const tipLeft = spTipX.val - tipW / 2
    const tipBlur = (1 - tipOp) * 4
    tooltip.style.width = `${tipW.toFixed(2)}px`
    tooltip.style.opacity = tipOp.toFixed(3)
    tooltip.style.transform = `translate3d(${tipLeft.toFixed(2)}px, ${spTipY.val.toFixed(2)}px, 0)`
    tooltip.style.filter = tipBlur > 0.1 ? `blur(${tipBlur.toFixed(2)}px)` : 'none'
  }
}

function tick(now: number) {
  if (disposed) {
    rafId = null
    return
  }
  const rawDt = Math.min(0.05, Math.max(0.001, (now - lastTime) / 1000))
  lastTime = now
  const steps = rawDt > 0.012 ? 2 : 1
  const dt = rawDt / steps
  const reduced = reducedMotion.value
  let moving = false

  for (let s = 0; s < steps; s++) {
    moving = stepSpring(spOpen, dt, reduced) || moving
    moving = stepSpring(spCollapsedScale, dt, reduced) || moving
    moving = stepSpring(spTipOpacity, dt, reduced) || moving
    moving = stepSpring(spTipY, dt, reduced) || moving
    moving = stepSpring(spTipX, dt, reduced) || moving
    moving = stepSpring(spTipW, dt, reduced) || moving
    for (const spring of orbHoverSprings) {
      moving = stepSpring(spring, dt, reduced) || moving
    }
  }

  renderFrame()

  if (moving) {
    rafId = requestAnimationFrame(tick)
  } else {
    rafId = null
  }
}

function ensureLoop() {
  if (rafId === null) {
    lastTime = performance.now()
    rafId = requestAnimationFrame(tick)
  }
}

/* ------------------------------ 交互事件 ------------------------------ */

function onTriggerEnter() {
  if (isOpen.value) return
  spCollapsedScale.target = 1.06
  ensureLoop()
}

function onTriggerLeave() {
  if (isOpen.value) return
  spCollapsedScale.target = 1
  ensureLoop()
}

function onTriggerDown() {
  if (isOpen.value) return
  spCollapsedScale.target = 0.94
  ensureLoop()
}

function onOrbEnter(key: StatusPickerStatus, idx: number) {
  if (!isOpen.value) return
  const spring = orbHoverSprings[idx]
  if (spring) spring.target = 1.07
  updateTooltipTarget(key)
}

function onOrbLeave(idx: number) {
  const spring = orbHoverSprings[idx]
  if (spring) spring.target = 1
  ensureLoop()
}

function onOrbDown(idx: number) {
  if (!isOpen.value) return
  const spring = orbHoverSprings[idx]
  if (spring) spring.target = 0.94
  ensureLoop()
}

function onOrbFocus(key: StatusPickerStatus, idx: number) {
  if (!isOpen.value) return
  const spring = orbHoverSprings[idx]
  if (spring) spring.target = 1.07
  updateTooltipTarget(key)
}

function onOrbBlur(idx: number) {
  const spring = orbHoverSprings[idx]
  if (spring) spring.target = 1
  ensureLoop()
}

function onOrbClick(key: StatusPickerStatus) {
  if (!isOpen.value) return
  closePicker(key)
}

function onShellLeave() {
  if (isOpen.value) updateTooltipTarget(null)
}

function onResize() {
  renderFrame()
}

function onDocumentClick(event: MouseEvent) {
  if (!isOpen.value) return
  const target = event.target
  if (target instanceof Node && shellRef.value?.contains(target)) return
  closePicker(null)
}

function onDocumentKeydown(event: KeyboardEvent) {
  if (event.key !== 'Escape' || !isOpen.value) return
  closePicker(null)
  triggerRef.value?.focus()
}

function onMediaChange(event: MediaQueryListEvent) {
  systemReducedMotion.value = event.matches
}

/* ------------------------------ 生命周期 ------------------------------ */

watch(
  () => props.status,
  (next) => {
    if (currentStatus.value === next) return
    currentStatus.value = next
    renderFrame()
  },
)

watch(
  () => props.open,
  (next) => {
    if (next) openPicker(false)
    else closePicker(null, false)
  },
)

watch(reducedMotion, (value) => {
  if (!value) return
  for (const spring of allSprings()) snapSpring(spring)
  renderFrame()
})

onMounted(() => {
  disposed = false
  orbEls = Array.from(
    shellRef.value?.querySelectorAll<HTMLButtonElement>('.status-orb') ?? [],
  )
  orbSvgs = orbEls.map((orb) => orb.querySelector('svg'))
  orbSheens = orbEls.map((orb) => orb.querySelector<HTMLElement>('.orb-sheen'))

  currentStatus.value = props.status

  if (typeof window !== 'undefined') {
    mediaQuery = window.matchMedia('(prefers-reduced-motion: reduce)')
    systemReducedMotion.value = mediaQuery.matches
    mediaQuery.addEventListener('change', onMediaChange)
  }

  measureAllLabels()
  spTipW.val = labelWidths.focus
  if (typeof document !== 'undefined' && document.fonts?.ready) {
    void document.fonts.ready.then(measureAllLabels)
  }

  if (props.open) {
    // 初始即展开：直接落到展开态，不播放收起 → 展开动画
    isOpen.value = true
    spOpen.val = 1
    spOpen.target = 1
    spCollapsedScale.val = 1
    spCollapsedScale.target = 1
  }

  renderFrame()

  window.addEventListener('resize', onResize)
  document.addEventListener('click', onDocumentClick)
  document.addEventListener('keydown', onDocumentKeydown)
})

onBeforeUnmount(() => {
  disposed = true
  if (rafId !== null) {
    cancelAnimationFrame(rafId)
    rafId = null
  }
  if (sheenTimer !== undefined) {
    window.clearTimeout(sheenTimer)
    sheenTimer = undefined
  }
  for (const timer of layerTimers) window.clearTimeout(timer)
  layerTimers.clear()
  mediaQuery?.removeEventListener('change', onMediaChange)
  window.removeEventListener('resize', onResize)
  document.removeEventListener('click', onDocumentClick)
  document.removeEventListener('keydown', onDocumentKeydown)
})
</script>

<template>
  <section
    :class="rootClass"
    :style="stageStyle"
    aria-label="头像状态选择器"
  >
    <div ref="clusterRef" class="avatar-cluster">
      <UAvatar class="avatar-wrap" :size="180" shape="circle">
        <img :src="avatarUrl" alt="用户头像" draggable="false" />
      </UAvatar>

      <div ref="anchorRef" class="picker-anchor">
        <div ref="tooltipRef" class="tooltip-pill" :aria-hidden="!tooltipVisible">
          <span
            v-for="layer in layers"
            :key="layer.id"
            class="tooltip-text-layer"
            :class="`is-${layer.state}`"
          >
            {{ layer.label }}
          </span>
        </div>

        <div
          ref="shellRef"
          class="picker-shell"
          :class="{ 'is-open': isOpen }"
          role="group"
          aria-label="状态选择"
          :data-open="isOpen"
        >
          <button
            ref="triggerRef"
            type="button"
            class="collapsed-trigger"
            :aria-expanded="isOpen"
            :aria-label="triggerLabel"
            @pointerenter="onTriggerEnter"
            @pointerleave="onTriggerLeave"
            @pointerdown="onTriggerDown"
            @click.stop="openPicker()"
          ></button>

          <button
            v-for="(key, idx) in STATUS_PICKER_STATUSES"
            :key="key"
            type="button"
            class="status-orb"
            :data-status="key"
            :data-label="STATUS_PICKER_LABELS[key]"
            :aria-label="`设为${STATUS_PICKER_LABELS[key]}`"
            :tabindex="isOpen ? 0 : -1"
            @pointerenter="onOrbEnter(key, idx)"
            @pointerleave="onOrbLeave(idx)"
            @pointerdown="onOrbDown(idx)"
            @focus="onOrbFocus(key, idx)"
            @blur="onOrbBlur(idx)"
            @click.stop="onOrbClick(key)"
          >
            <svg
              v-if="key === 'online'"
              viewBox="0 0 24 24"
              fill="currentColor"
              aria-hidden="true"
            >
              <path
                d="M12 3.5C6.75 3.5 2.5 7.12 2.5 11.6c0 1.98.83 3.8 2.2 5.2-.15 1.25-.67 2.48-1.42 3.36-.18.21-.02.53.26.5 1.85-.2 3.45-.86 4.65-1.66 1.18.39 2.46.6 3.81.6 5.25 0 9.5-3.62 9.5-8.1S17.25 3.5 12 3.5z"
              />
            </svg>
            <svg
              v-else-if="key === 'focus'"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="2.1"
              stroke-linecap="round"
              stroke-linejoin="round"
              aria-hidden="true"
            >
              <circle cx="12" cy="12" r="8.5" />
              <circle cx="12" cy="12" r="5" />
              <circle cx="12" cy="12" r="1.7" fill="currentColor" stroke="none" />
            </svg>
            <svg v-else viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <path
                d="M18.4 15.6c-.7-.8-1.15-2-1.15-3.95V10.5c0-2.66-1.7-4.9-4.1-5.65V4.2a1.15 1.15 0 1 0-2.3 0v.65a5.98 5.98 0 0 0-1.93 1.05l9.48 9.7z"
                fill="currentColor"
              />
              <path
                d="M6.75 9.25v2.4c0 1.95-.45 3.15-1.15 3.95-.4.45-.5.95-.25 1.38.22.38.65.62 1.15.62h9.35L6.75 9.25z"
                fill="currentColor"
              />
              <path
                d="M14.4 18.8a2.45 2.45 0 0 1-4.8 0h4.8z"
                fill="currentColor"
              />
              <path
                d="M4.2 4.2L19.8 19.8"
                stroke="currentColor"
                stroke-width="2.3"
                stroke-linecap="round"
              />
            </svg>
            <span class="orb-sheen" aria-hidden="true"></span>
          </button>
        </div>
      </div>
    </div>

    <span ref="measurerRef" class="tooltip-measurer" aria-hidden="true"></span>
  </section>
</template>

<style scoped>
.u-status-picker {
  --online: #22d44a;
  --focus: #f7c508;
  --dnd: #f26f14;
  color-scheme: light;
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 100%;
  min-height: var(--picker-height, 540px);
  overflow: hidden;
  background-color: #f5f5f5;
  color: #1c1c1e;
  font-family: 'Inter', -apple-system, BlinkMacSystemFont, 'SF Pro Text', 'Helvetica Neue',
    sans-serif;
  font-synthesis: none;
  -webkit-font-smoothing: antialiased;
  -moz-osx-font-smoothing: grayscale;
  user-select: none;
}

.u-status-picker *,
.u-status-picker *::before,
.u-status-picker *::after {
  box-sizing: border-box;
  margin: 0;
  padding: 0;
}

/* 组件锚点：居中固定，展开时头像本身不移动、不缩放 */
.avatar-cluster {
  position: relative;
  width: 180px;
  height: 180px;
  transform-origin: center center;
  will-change: transform;
}

/* 由 UAvatar 承载的圆形插画头像 — 展开状态下保持原尺寸 */
.avatar-wrap.u-avatar {
  position: relative;
  display: flex;
  width: 180px;
  height: 180px;
  border-radius: 50%;
  box-shadow:
    0 18px 38px rgba(0, 0, 0, 0.09),
    0 4px 12px rgba(0, 0, 0, 0.04);
  overflow: hidden;
  background-color: #e6ebe3;
  color: inherit;
  transform-origin: center center;
  will-change: transform;
}

.avatar-wrap img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
  pointer-events: none;
}

/* 锚定在头像右上肩部的液态玻璃状态选择器 */
.picker-anchor {
  position: absolute;
  left: 114px;
  top: -6px;
  z-index: 20;
  transform-origin: 0 0;
  will-change: transform;
}

/* 悬浮在展开态上方的形变液态玻璃提示胶囊 */
.tooltip-pill {
  position: absolute;
  bottom: calc(100% + 14px);
  left: 0;
  height: 48px;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.88);
  backdrop-filter: blur(18px) saturate(165%);
  -webkit-backdrop-filter: blur(18px) saturate(165%);
  box-shadow:
    inset 0 1px 0 rgba(255, 255, 255, 0.96),
    0 0 0 1px rgba(0, 0, 0, 0.075),
    0 6px 18px rgba(0, 0, 0, 0.055);
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
  pointer-events: none;
  opacity: 0;
  will-change: transform, width, opacity, filter;
}

/* 提示胶囊上清晰的定向液态玻璃折射描边 */
.tooltip-pill::after {
  content: '';
  position: absolute;
  inset: 0;
  border-radius: 999px;
  padding: 1.25px;
  background: linear-gradient(
    90deg,
    rgba(120, 126, 134, 0.42) 0%,
    rgba(255, 255, 255, 0.92) 22%,
    rgba(255, 255, 255, 0.92) 78%,
    rgba(120, 126, 134, 0.42) 100%
  );
  -webkit-mask:
    linear-gradient(#fff 0 0) content-box,
    linear-gradient(#fff 0 0);
  mask:
    linear-gradient(#fff 0 0) content-box,
    linear-gradient(#fff 0 0);
  -webkit-mask-composite: xor;
  mask-composite: exclude;
  pointer-events: none;
  z-index: 6;
}

.tooltip-text-layer {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  white-space: nowrap;
  font-size: 20px;
  font-weight: 500;
  letter-spacing: 0.01em;
  color: #1c1c1e;
  padding: 0 22px;
  transition:
    opacity 220ms cubic-bezier(0.22, 1, 0.36, 1),
    filter 220ms cubic-bezier(0.22, 1, 0.36, 1),
    transform 240ms cubic-bezier(0.22, 1, 0.36, 1);
  will-change: opacity, filter, transform;
}

.tooltip-text-layer.is-entering {
  opacity: 0;
  filter: blur(4px);
  transform: scale(0.92);
}

.tooltip-text-layer.is-visible {
  opacity: 1;
  filter: blur(0px);
  transform: scale(1);
}

.tooltip-text-layer.is-exiting {
  opacity: 0;
  filter: blur(4px);
  transform: scale(0.92);
}

/* 用于精确测量提示气泡宽度的隐藏节点 */
.tooltip-measurer {
  position: fixed;
  top: -9999px;
  left: -9999px;
  visibility: hidden;
  display: inline-block;
  white-space: nowrap;
  font-family: 'Inter', -apple-system, BlinkMacSystemFont, 'SF Pro Text', 'Helvetica Neue',
    sans-serif;
  font-size: 20px;
  font-weight: 500;
  letter-spacing: 0.01em;
  padding: 0 24px;
}

/* 外层液态玻璃形变胶囊 — 高通透玻璃 + 清晰定向描边 */
.picker-shell {
  position: relative;
  width: 72px;
  height: 72px;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.5);
  backdrop-filter: blur(14px) saturate(160%);
  -webkit-backdrop-filter: blur(14px) saturate(160%);
  box-shadow:
    inset 0 1.5px 1px rgba(255, 255, 255, 0.92),
    inset 0 -1.5px 2px rgba(255, 255, 255, 0.55),
    0 6px 20px rgba(0, 0, 0, 0.045);
  overflow: hidden;
  cursor: pointer;
  will-change: width, height, transform;
}

/* 水晶质感的液态玻璃定向边缘（左右偏暗折射、上下明亮） */
.picker-shell::after {
  content: '';
  position: absolute;
  inset: 0;
  border-radius: 999px;
  padding: 1.35px;
  background: linear-gradient(
    90deg,
    rgba(110, 116, 124, 0.48) 0%,
    rgba(235, 238, 242, 0.78) 18%,
    rgba(255, 255, 255, 0.94) 50%,
    rgba(235, 238, 242, 0.78) 82%,
    rgba(110, 116, 124, 0.48) 100%
  );
  -webkit-mask:
    linear-gradient(#fff 0 0) content-box,
    linear-gradient(#fff 0 0);
  mask:
    linear-gradient(#fff 0 0) content-box,
    linear-gradient(#fff 0 0);
  -webkit-mask-composite: xor;
  mask-composite: exclude;
  pointer-events: none;
  z-index: 8;
}

.picker-shell.is-open {
  cursor: default;
}

/* 收起态覆盖完整玻璃圆的触发按钮，保留键盘可达性 */
.collapsed-trigger {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  border: none;
  background: transparent;
  border-radius: 999px;
  cursor: pointer;
  z-index: 10;
  outline: none;
}

.collapsed-trigger:focus-visible {
  box-shadow: inset 0 0 0 2.5px rgba(28, 28, 30, 0.35);
}

.picker-shell.is-open .collapsed-trigger {
  pointer-events: none;
  display: none;
}

/* 纯平实色状态圆点 — 无静态高光、穹顶或外发光 */
.status-orb {
  position: absolute;
  left: 0;
  top: 0;
  width: 76px;
  height: 76px;
  border-radius: 50%;
  border: none;
  display: flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
  outline: none;
  overflow: hidden;
  transform-origin: center center;
  will-change: transform, opacity, filter;
}

.status-orb[data-status='online'] {
  background-color: var(--online);
}

.status-orb[data-status='focus'] {
  background-color: var(--focus);
}

.status-orb[data-status='dnd'] {
  background-color: var(--dnd);
}

.status-orb:focus-visible {
  box-shadow: 0 0 0 2.5px rgba(28, 28, 30, 0.35);
}

.status-orb svg {
  position: relative;
  z-index: 2;
  width: 38px;
  height: 38px;
  display: block;
  color: #ffffff;
  pointer-events: none;
  will-change: transform, opacity;
}

/* 仅在选中时触发、严格裁剪在圆点内部的柔和斜向高光扫过 */
.orb-sheen {
  position: absolute;
  inset: -50%;
  z-index: 3;
  background: linear-gradient(
    130deg,
    rgba(255, 255, 255, 0) 24%,
    rgba(255, 255, 255, 0.72) 50%,
    rgba(255, 255, 255, 0) 76%
  );
  transform: translate3d(-115%, -115%, 0);
  pointer-events: none;
  opacity: 0;
}

.orb-sheen.is-sweeping {
  animation: u-status-picker-sheen 640ms cubic-bezier(0.25, 0.85, 0.35, 1) forwards;
}

@keyframes u-status-picker-sheen {
  0% {
    opacity: 0;
    transform: translate3d(-105%, -105%, 0);
  }
  18% {
    opacity: 1;
  }
  82% {
    opacity: 1;
  }
  100% {
    opacity: 0;
    transform: translate3d(105%, 105%, 0);
  }
}

@media (max-width: 560px) {
  .u-status-picker {
    padding: 0 12px;
  }
}

.u-status-picker--reduced-motion *,
.u-status-picker--reduced-motion *::before,
.u-status-picker--reduced-motion *::after {
  animation-duration: 0.01ms !important;
  transition-duration: 0.01ms !important;
}

@media (prefers-reduced-motion: reduce) {
  .u-status-picker *,
  .u-status-picker *::before,
  .u-status-picker *::after {
    animation-duration: 0.01ms !important;
    transition-duration: 0.01ms !important;
  }
}
</style>
