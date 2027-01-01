<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, useSlots, watch } from 'vue'
import { createNamespace } from '@/utils/com-factory'

type AlertVariant = 'info' | 'error' | 'warning' | 'success'

const props = withDefaults(defineProps<{
  /** Ant Design 兼容别名，优先于 variant。 */
  type?: AlertVariant
  variant?: AlertVariant
  message?: string
  description?: string
  showIcon?: boolean
  icon?: string
  action?: string
  closable?: boolean
  closeLabel?: string
  banner?: boolean
  role?: string
}>(), {
  type: undefined,
  variant: 'info',
  message: '',
  description: '',
  showIcon: false,
  icon: '',
  action: '',
  closable: false,
  closeLabel: '关闭提示',
  banner: false,
})

const emit = defineEmits<{
  close: [event: MouseEvent]
  afterClose: []
}>()

const slots = useSlots()
const bem = createNamespace('alert')
const closed = ref(false)
let unmounted = false

const resolvedVariant = computed<AlertVariant>(() => props.type ?? props.variant)
const resolvedRole = computed(
  () => props.role ?? (resolvedVariant.value === 'error' ? 'alert' : 'status'),
)
const hasMessage = computed(() => Boolean(props.message || slots.message))
const hasDescription = computed(() => Boolean(props.description || slots.description))
const hasAction = computed(() => Boolean(props.action || slots.action))

const classes = computed(() => bem(undefined, {
  [resolvedVariant.value]: true,
  banner: props.banner,
  'with-icon': props.showIcon,
  closable: props.closable && !closed.value,
}))

function handleClose(event: MouseEvent) {
  if (!props.closable) return
  closed.value = true
  emit('close', event)
  nextTick(() => {
    if (!unmounted) emit('afterClose')
  })
}

watch(
  () => props.closable,
  (closable) => {
    if (closable) closed.value = false
  },
)

onBeforeUnmount(() => {
  unmounted = true
})
</script>

<template>
  <div v-if="!closed" :class="classes" :role="resolvedRole">
    <span v-if="showIcon" :class="bem('icon')" aria-hidden="true">
      <slot name="icon">
        <span v-if="icon">{{ icon }}</span>
        <svg
          v-else-if="resolvedVariant === 'success'"
          :class="bem('icon-svg')"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="1.8"
          stroke-linecap="round"
          stroke-linejoin="round"
        >
          <circle cx="12" cy="12" r="9.25" />
          <path d="m8 12.2 2.6 2.6 5.4-5.6" />
        </svg>
        <svg
          v-else-if="resolvedVariant === 'warning'"
          :class="bem('icon-svg')"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="1.8"
          stroke-linecap="round"
          stroke-linejoin="round"
        >
          <circle cx="12" cy="12" r="9.25" />
          <path d="M12 7.5v5.4" />
          <circle cx="12" cy="16.3" r="1" fill="currentColor" stroke="none" />
        </svg>
        <svg
          v-else-if="resolvedVariant === 'error'"
          :class="bem('icon-svg')"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="1.8"
          stroke-linecap="round"
          stroke-linejoin="round"
        >
          <circle cx="12" cy="12" r="9.25" />
          <path d="m9 9 6 6m0-6-6 6" />
        </svg>
        <svg
          v-else
          :class="bem('icon-svg')"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="1.8"
          stroke-linecap="round"
          stroke-linejoin="round"
        >
          <circle cx="12" cy="12" r="9.25" />
          <path d="M12 10.8v5.7" />
          <circle cx="12" cy="7.6" r="1" fill="currentColor" stroke="none" />
        </svg>
      </slot>
    </span>

    <div :class="bem('content')">
      <div v-if="hasMessage" :class="bem('message')">
        <slot name="message">{{ message }}</slot>
      </div>
      <div v-if="hasDescription" :class="bem('description')">
        <slot name="description">{{ description }}</slot>
      </div>
      <div v-if="$slots.default" :class="bem('body', { secondary: hasMessage || hasDescription })">
        <slot />
      </div>
    </div>

    <div v-if="hasAction" :class="bem('action')">
      <slot name="action">{{ action }}</slot>
    </div>

    <button
      v-if="closable"
      type="button"
      :class="bem('close')"
      :aria-label="closeLabel"
      :title="closeLabel"
      @click="handleClose"
    >
      <slot name="closeIcon">
        <svg
          :class="bem('close-svg')"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          stroke-linecap="round"
          aria-hidden="true"
        >
          <path d="m6 6 12 12M18 6 6 18" />
        </svg>
      </slot>
    </button>
  </div>
</template>

<style scoped>
.u-alert {
  --alert-accent: var(--accent);
  --alert-bg: var(--accent-10);
  --alert-border: var(--accent-20);
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 10px 14px;
  border: 1px solid var(--alert-border);
  border-radius: 10px;
  background: var(--alert-bg);
  color: var(--text);
  font-size: 13px;
  line-height: 1.6;
  transition: background-color 0.2s ease, border-color 0.2s ease;
}

.u-alert--info {
  --alert-accent: var(--accent);
  --alert-bg: var(--accent-10);
  --alert-border: var(--accent-20);
}

.u-alert--success {
  --alert-accent: var(--success);
  --alert-bg: var(--success-10);
  --alert-border: rgba(16, 185, 129, 0.28);
}

.u-alert--warning {
  --alert-accent: var(--warning);
  --alert-bg: var(--warning-10);
  --alert-border: rgba(245, 158, 11, 0.32);
}

.u-alert--error {
  --alert-accent: var(--danger);
  --alert-bg: var(--danger-10);
  --alert-border: rgba(239, 68, 68, 0.3);
}

.u-alert--banner {
  padding: 9px 16px;
  border-width: 0;
  border-radius: 0;
}

.u-alert__icon {
  display: inline-flex;
  flex: 0 0 auto;
  align-items: center;
  justify-content: center;
  min-width: 16px;
  margin-top: 2px;
  color: var(--alert-accent);
  font-size: 16px;
  line-height: 1;
}

.u-alert__icon-svg {
  display: block;
  width: 16px;
  height: 16px;
}

.u-alert__icon :slotted(svg) {
  display: block;
  width: 16px;
  height: 16px;
}

.u-alert__content {
  display: flex;
  flex: 1 1 auto;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}

.u-alert__message {
  color: var(--text);
  font-size: 13px;
  font-weight: 600;
  line-height: 1.55;
  overflow-wrap: anywhere;
}

.u-alert__description {
  color: var(--text-muted);
  font-size: 12.5px;
  line-height: 1.65;
  overflow-wrap: anywhere;
}

.u-alert__body {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
  overflow-wrap: anywhere;
}

.u-alert__body--secondary {
  color: var(--text-muted);
  font-size: 12.5px;
  line-height: 1.65;
}

.u-alert__action {
  display: flex;
  flex: 0 0 auto;
  align-items: center;
  gap: 8px;
  margin-left: auto;
  color: var(--text-muted);
  font-size: 12px;
  white-space: nowrap;
}

.u-alert__close {
  display: inline-flex;
  flex: 0 0 auto;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  margin: -2px -6px -2px 0;
  padding: 0;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: 13px;
  line-height: 1;
  cursor: pointer;
  transition: background-color 0.18s ease, color 0.18s ease;
}

.u-alert__close:hover {
  background: var(--muted-10);
  color: var(--text);
}

.u-alert__close:focus-visible {
  outline: 2px solid var(--alert-accent);
  outline-offset: 1px;
}

.u-alert__close-svg {
  display: block;
  width: 14px;
  height: 14px;
}

.u-alert__close :slotted(svg) {
  display: block;
  width: 14px;
  height: 14px;
}
</style>
