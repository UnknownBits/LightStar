<script setup lang="ts">
import {
  computed,
  isVNode,
  onBeforeUnmount,
  ref,
  Text,
  useAttrs,
  useSlots,
  watch,
  type CSSProperties,
} from 'vue'
import { createNamespace } from '@/utils/com-factory'

type ButtonSize = 'small' | 'medium' | 'large'
type ButtonType =
  | 'primary'
  | 'default'
  | 'dashed'
  | 'text'
  | 'link'
  | 'info'
  | 'success'
  | 'warning'
  | 'danger'
type ButtonColor =
  | 'default'
  | 'primary'
  | 'danger'
  | 'blue'
  | 'purple'
  | 'cyan'
  | 'green'
  | 'magenta'
  | 'pink'
  | 'red'
  | 'orange'
  | 'yellow'
  | 'volcano'
  | 'geekblue'
  | 'lime'
  | 'gold'
type ButtonVariant = 'outlined' | 'dashed' | 'solid' | 'filled' | 'text' | 'link'
type ButtonShape = 'default' | 'circle' | 'round'
type ButtonHtmlType = 'button' | 'submit' | 'reset'
type ButtonIconPlacement = 'start' | 'end'
type ButtonLoading = boolean | { delay?: number; icon?: string }
type ButtonSemantic = 'root' | 'icon' | 'content' | 'loadingIcon'

const props = withDefaults(defineProps<{
  size?: ButtonSize
  /** 语法糖：兼容旧语义色与 Ant Design 的 default / dashed / text / link；默认 primary 保持旧调用外观 */
  type?: ButtonType
  /** 按钮颜色，与 variant 组合使用；优先级高于 type */
  color?: ButtonColor
  /** 按钮变体，与 color 组合使用；优先级高于 type */
  variant?: ButtonVariant
  shape?: ButtonShape
  /** htmlType 的旧别名 */
  nativeType?: ButtonHtmlType
  htmlType?: ButtonHtmlType
  disabled?: boolean
  block?: boolean
  /** 旧别名，等价于 variant="outlined" */
  outline?: boolean
  danger?: boolean
  ghost?: boolean
  loading?: ButtonLoading
  icon?: string
  iconPlacement?: ButtonIconPlacement
  href?: string
  target?: string
  autoInsertSpace?: boolean
  classNames?: Partial<Record<ButtonSemantic, string>>
  styles?: Partial<Record<ButtonSemantic, CSSProperties>>
}>(), {
  size: 'medium',
  type: 'primary',
  color: undefined,
  variant: undefined,
  shape: 'default',
  nativeType: undefined,
  htmlType: undefined,
  disabled: false,
  block: false,
  outline: false,
  danger: false,
  ghost: false,
  loading: false,
  icon: undefined,
  iconPlacement: 'start',
  href: undefined,
  target: undefined,
  autoInsertSpace: true,
  classNames: undefined,
  styles: undefined,
})

const emit = defineEmits<{
  click: [event: MouseEvent]
}>()

defineOptions({ inheritAttrs: false })

const attrs = useAttrs()
const slots = useSlots()
const bem = createNamespace('button')

/** type 语法糖到 color + variant 的映射（Ant Design：color/variant 优先于 type） */
const TYPE_MAP: Record<ButtonType, { color: ButtonColor; variant: ButtonVariant }> = {
  primary: { color: 'primary', variant: 'solid' },
  default: { color: 'default', variant: 'outlined' },
  dashed: { color: 'default', variant: 'dashed' },
  text: { color: 'default', variant: 'text' },
  link: { color: 'default', variant: 'link' },
  info: { color: 'blue', variant: 'solid' },
  success: { color: 'green', variant: 'solid' },
  warning: { color: 'gold', variant: 'solid' },
  danger: { color: 'danger', variant: 'solid' },
}

const resolvedColor = computed<ButtonColor>(() => {
  if (props.color) return props.color
  if (props.danger) return 'danger'
  return TYPE_MAP[props.type]?.color ?? 'primary'
})

const resolvedVariant = computed<ButtonVariant>(() => {
  if (props.variant) return props.variant
  if (props.outline) return 'outlined'
  return TYPE_MAP[props.type]?.variant ?? 'solid'
})

const resolvedHtmlType = computed<ButtonHtmlType>(
  () => props.htmlType ?? props.nativeType ?? 'button',
)
const isLink = computed(() => Boolean(props.href))
const linkRel = computed(
  () => (attrs.rel as string | undefined) ?? (props.target === '_blank' ? 'noopener noreferrer' : undefined),
)

const isLoading = ref(false)
const loadingIcon = computed(() => (typeof props.loading === 'object' ? props.loading.icon : undefined))
let loadingTimer: ReturnType<typeof setTimeout> | undefined

function clearLoadingTimer() {
  if (loadingTimer !== undefined) {
    clearTimeout(loadingTimer)
    loadingTimer = undefined
  }
}

watch(
  () => props.loading,
  (loading) => {
    clearLoadingTimer()
    if (!loading) {
      isLoading.value = false
      return
    }
    const delay = typeof loading === 'object' ? loading.delay : undefined
    if (delay && delay > 0) {
      loadingTimer = setTimeout(() => {
        isLoading.value = true
        loadingTimer = undefined
      }, delay)
    } else {
      isLoading.value = true
    }
  },
  { immediate: true },
)

onBeforeUnmount(clearLoadingTimer)

const inactive = computed(() => props.disabled || isLoading.value)
const hasIcon = computed(() => Boolean(props.icon || slots.icon))
const isIconOnly = computed(() => !slots.default && (hasIcon.value || isLoading.value))
const iconAtStart = computed(() => props.iconPlacement !== 'end')
const showIconBefore = computed(() => iconAtStart.value && (hasIcon.value || isLoading.value))
const showIconAfter = computed(() => !iconAtStart.value && (hasIcon.value || isLoading.value))

/** Ant Design autoInsertSpace：两字中文文本默认插入空格，如「确定」→「确 定」 */
const defaultLabel = computed(() => {
  if (!props.autoInsertSpace) return null
  const nodes = slots.default?.()
  if (!nodes || nodes.length !== 1) return null
  const node = nodes[0]
  if (!isVNode(node) || node.type !== Text || typeof node.children !== 'string') return null
  const text = node.children.trim()
  return /^[\u3400-\u9fff]{2}$/.test(text) ? text.split('').join(' ') : null
})

const classes = computed(() => bem(undefined, {
  [resolvedColor.value]: true,
  [resolvedVariant.value]: true,
  [props.size]: true,
  [props.shape]: true,
  block: props.block,
  ghost: props.ghost,
  'icon-only': isIconOnly.value,
  disabled: inactive.value,
  loading: isLoading.value,
}))

const rootClass = computed(() => [classes.value, props.classNames?.root, attrs.class])
const rootStyle = computed(() => [props.styles?.root, attrs.style] as CSSProperties[])

const rootAttrs = computed(() => {
  const { class: _class, style: _style, ...rest } = attrs
  return rest
})

const elementProps = computed(() => {
  if (isLink.value) {
    return {
      href: inactive.value ? undefined : props.href,
      target: props.target,
      rel: linkRel.value,
      'aria-disabled': inactive.value ? 'true' : undefined,
      'aria-busy': isLoading.value ? 'true' : undefined,
      tabindex: inactive.value ? -1 : attrs.tabindex,
    }
  }
  return {
    type: resolvedHtmlType.value,
    disabled: inactive.value,
    'aria-busy': isLoading.value ? 'true' : undefined,
  }
})

const boundAttrs = computed(() => ({ ...rootAttrs.value, ...elementProps.value }))

function handleClick(event: MouseEvent) {
  if (inactive.value) {
    event.preventDefault()
    event.stopPropagation()
    return
  }
  emit('click', event)
}
</script>

<template>
  <component
    :is="isLink ? 'a' : 'button'"
    v-bind="boundAttrs"
    :class="rootClass"
    :style="rootStyle"
    @click="handleClick"
  >
    <span
      v-if="showIconBefore"
      :class="[bem('icon'), classNames?.icon]"
      :style="styles?.icon"
      aria-hidden="true"
    >
      <slot v-if="isLoading" name="loadingIcon">
        <span v-if="loadingIcon">{{ loadingIcon }}</span>
        <svg v-else :class="bem('loading-svg')" viewBox="0 0 24 24" fill="none">
          <circle cx="12" cy="12" r="9" stroke="currentColor" stroke-opacity=".25" stroke-width="2.4" />
          <path d="M21 12a9 9 0 0 0-9-9" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" />
        </svg>
      </slot>
      <slot v-else name="icon">
        <span v-if="icon">{{ icon }}</span>
      </slot>
    </span>

    <span
      v-if="slots.default"
      :class="[bem('content'), classNames?.content]"
      :style="styles?.content"
    >
      <template v-if="defaultLabel">{{ defaultLabel }}</template>
      <slot v-else />
    </span>

    <span
      v-if="showIconAfter"
      :class="[bem('icon'), classNames?.icon]"
      :style="styles?.icon"
      aria-hidden="true"
    >
      <slot v-if="isLoading" name="loadingIcon">
        <span v-if="loadingIcon">{{ loadingIcon }}</span>
        <svg v-else :class="bem('loading-svg')" viewBox="0 0 24 24" fill="none">
          <circle cx="12" cy="12" r="9" stroke="currentColor" stroke-opacity=".25" stroke-width="2.4" />
          <path d="M21 12a9 9 0 0 0-9-9" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" />
        </svg>
      </slot>
      <slot v-else name="icon">
        <span v-if="icon">{{ icon }}</span>
      </slot>
    </span>
  </component>
</template>

<style scoped>
.u-button {
  --btn-color: var(--accent);
  --btn-color-hover: var(--btn-color);
  --btn-color-tint: var(--accent-10);
  --btn-color-tint-hover: var(--accent-20);
  --btn-on-color: #fff;
  --btn-height: 32px;
  --btn-padding-inline: 15px;
  --btn-radius: 6px;
  --btn-font-size: 14px;
  --btn-icon-gap: 8px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: var(--btn-icon-gap);
  height: var(--btn-height);
  padding: 0 var(--btn-padding-inline);
  border: 1px solid transparent;
  border-radius: var(--btn-radius);
  background: transparent;
  color: var(--text);
  font: inherit;
  font-size: var(--btn-font-size);
  font-weight: 500;
  line-height: 1;
  white-space: nowrap;
  vertical-align: middle;
  text-decoration: none;
  cursor: pointer;
  user-select: none;
  transition: background-color 0.2s ease, border-color 0.2s ease, color 0.2s ease,
    box-shadow 0.2s ease, filter 0.2s ease, opacity 0.2s ease;
}

/* Ant Design 尺寸 Token：small 24 / medium 32 / large 40 */
.u-button--small {
  --btn-height: 24px;
  --btn-padding-inline: 7px;
  --btn-radius: 4px;
  --btn-font-size: 14px;
}

.u-button--medium {
  --btn-height: 32px;
  --btn-padding-inline: 15px;
  --btn-radius: 6px;
  --btn-font-size: 14px;
}

.u-button--large {
  --btn-height: 40px;
  --btn-padding-inline: 15px;
  --btn-radius: 8px;
  --btn-font-size: 16px;
}

/* 颜色 token */
.u-button--primary {
  --btn-color: var(--accent);
  --btn-color-tint: var(--accent-10);
  --btn-color-tint-hover: var(--accent-20);
  --btn-on-color: #fff;
}

.u-button--default {
  --btn-color: var(--text);
  --btn-color-tint: var(--muted-10);
  --btn-color-tint-hover: rgba(148, 163, 184, 0.24);
  --btn-on-color: var(--surface-strong);
}

.u-button--danger,
.u-button--red {
  --btn-color: var(--danger);
  --btn-color-tint: var(--danger-10);
  --btn-color-tint-hover: rgba(239, 68, 68, 0.2);
  --btn-on-color: #fff;
}

.u-button--blue {
  --btn-color: var(--accent);
  --btn-color-tint: var(--accent-10);
  --btn-color-tint-hover: var(--accent-20);
  --btn-on-color: #fff;
}

.u-button--green {
  --btn-color: var(--success);
  --btn-color-tint: var(--success-10);
  --btn-color-tint-hover: rgba(16, 185, 129, 0.22);
  --btn-on-color: #fff;
}

.u-button--gold,
.u-button--orange {
  --btn-color: var(--warning);
  --btn-color-tint: var(--warning-10);
  --btn-color-tint-hover: rgba(245, 158, 11, 0.24);
  --btn-on-color: #3b2600;
}

.u-button--cyan { --btn-color: #13c2c2; --btn-color-tint: rgba(19, 194, 194, 0.12); --btn-color-tint-hover: rgba(19, 194, 194, 0.22); }
.u-button--purple { --btn-color: #722ed1; --btn-color-tint: rgba(114, 46, 209, 0.12); --btn-color-tint-hover: rgba(114, 46, 209, 0.2); }
.u-button--magenta,
.u-button--pink { --btn-color: #eb2f96; --btn-color-tint: rgba(235, 47, 150, 0.12); --btn-color-tint-hover: rgba(235, 47, 150, 0.2); }
.u-button--yellow { --btn-color: #d4b106; --btn-color-tint: rgba(212, 177, 6, 0.14); --btn-color-tint-hover: rgba(212, 177, 6, 0.24); --btn-on-color: #3b2600; }
.u-button--volcano { --btn-color: #fa541c; --btn-color-tint: rgba(250, 84, 28, 0.12); --btn-color-tint-hover: rgba(250, 84, 28, 0.22); }
.u-button--geekblue { --btn-color: #2f54eb; --btn-color-tint: rgba(47, 84, 235, 0.12); --btn-color-tint-hover: rgba(47, 84, 235, 0.2); }
.u-button--lime { --btn-color: #7cb305; --btn-color-tint: rgba(124, 179, 5, 0.14); --btn-color-tint-hover: rgba(124, 179, 5, 0.24); }

/* 变体 */
.u-button--solid {
  background: var(--btn-color);
  color: var(--btn-on-color);
  box-shadow: 0 2px 0 rgba(0, 0, 0, 0.04);
}

.u-button--solid:hover:not(:disabled):not(.u-button--disabled) {
  filter: brightness(1.08);
}

.u-button--solid:active:not(:disabled):not(.u-button--disabled) {
  filter: brightness(0.94);
  box-shadow: none;
}

.u-button--outlined,
.u-button--dashed {
  border-color: var(--btn-color);
  color: var(--btn-color);
  box-shadow: 0 2px 0 rgba(0, 0, 0, 0.02);
}

.u-button--default.u-button--outlined,
.u-button--default.u-button--dashed {
  border-color: var(--border);
  color: var(--text);
}

.u-button--dashed {
  border-style: dashed;
}

.u-button--outlined:hover:not(:disabled):not(.u-button--disabled),
.u-button--dashed:hover:not(:disabled):not(.u-button--disabled) {
  background: var(--btn-color-tint);
  border-color: var(--btn-color-hover);
  color: var(--btn-color-hover);
}

.u-button--default.u-button--outlined:hover:not(:disabled):not(.u-button--disabled),
.u-button--default.u-button--dashed:hover:not(:disabled):not(.u-button--disabled) {
  border-color: var(--accent);
  color: var(--accent);
  background: var(--accent-10);
}

.u-button--filled {
  background: var(--btn-color-tint);
  color: var(--btn-color);
}

.u-button--filled:hover:not(:disabled):not(.u-button--disabled) {
  background: var(--btn-color-tint-hover);
}

.u-button--text {
  color: var(--btn-color);
}

.u-button--text:hover:not(:disabled):not(.u-button--disabled) {
  background: var(--btn-color-tint);
}

.u-button--link {
  color: var(--btn-color);
}

.u-button--link:hover:not(:disabled):not(.u-button--disabled) {
  text-decoration: underline;
  text-underline-offset: 3px;
}

.u-button--ghost {
  background: transparent;
  border-color: var(--btn-color);
  color: var(--btn-color);
  box-shadow: none;
}

.u-button--ghost:hover:not(:disabled):not(.u-button--disabled) {
  background: var(--btn-color-tint);
}

.u-button--default.u-button--ghost {
  --btn-color: #fff;
  --btn-color-tint: rgba(255, 255, 255, 0.14);
}

.u-button--danger.u-button--ghost {
  --btn-color: #ff7875;
  --btn-color-tint: rgba(255, 120, 117, 0.14);
}

.u-button:focus-visible {
  outline: 2px solid var(--btn-color);
  outline-offset: 2px;
}

.u-button:disabled,
.u-button--disabled {
  opacity: 0.5;
  cursor: not-allowed;
  box-shadow: none;
}

.u-button--disabled:hover {
  filter: none;
  text-decoration: none;
}

/* 形状与布局 */
.u-button--round {
  border-radius: 999px;
}

.u-button--circle {
  width: var(--btn-height);
  padding: 0;
  border-radius: 50%;
}

.u-button--icon-only {
  width: var(--btn-height);
  padding: 0;
}

.u-button--block {
  width: 100%;
}

.u-button__icon {
  display: inline-flex;
  flex: 0 0 auto;
  align-items: center;
  justify-content: center;
  font-size: 1em;
  line-height: 1;
}

.u-button__icon :slotted(svg) {
  display: block;
  width: 1em;
  height: 1em;
}

.u-button__content {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: var(--btn-icon-gap);
  min-width: 0;
}

.u-button__loading-svg {
  display: block;
  width: 1em;
  height: 1em;
  animation: u-button-spin 0.9s linear infinite;
}

@keyframes u-button-spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
