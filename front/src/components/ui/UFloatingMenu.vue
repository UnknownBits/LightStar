<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, useId, watch, type CSSProperties } from 'vue'
import { createNamespace } from '@/utils/com-factory'
import type { FloatingMenuItem } from '@/utils/ui'

type FloatingMenuPosition = 'bottom-right' | 'bottom-left' | 'top-right' | 'top-left'

const props = withDefaults(defineProps<{
  items: FloatingMenuItem[]
  label?: string
  openLabel?: string
  closeLabel?: string
  position?: FloatingMenuPosition
  /** 是否相对于视口固定；关闭后变为相对最近定位祖先的绝对定位，便于嵌入预览容器。 */
  fixed?: boolean
  offset?: number
  closeOnSelect?: boolean
  closeOnOutsideClick?: boolean
}>(), {
  label: '快捷操作',
  openLabel: '打开快捷菜单',
  closeLabel: '关闭快捷菜单',
  position: 'bottom-right',
  fixed: true,
  offset: 24,
  closeOnSelect: true,
  closeOnOutsideClick: true,
})

const emit = defineEmits<{
  select: [item: FloatingMenuItem]
}>()

const open = defineModel<boolean>({ default: false })
const bem = createNamespace('floating-menu')
const rootRef = ref<HTMLElement | null>(null)
const triggerRef = ref<HTMLButtonElement | null>(null)
const panelRef = ref<HTMLElement | null>(null)
const panelId = `u-floating-menu-${useId()}`

const rootStyle = computed(() => ({
  '--u-floating-menu-offset': `${props.offset}px`,
}) as CSSProperties)

const rootClass = computed(() => bem(undefined, {
  [props.position]: true,
  fixed: props.fixed,
  open: open.value,
}))

function focusableItems(): HTMLButtonElement[] {
  if (!panelRef.value) return []
  return Array.from(
    panelRef.value.querySelectorAll<HTMLButtonElement>('[role="menuitem"]:not(:disabled)'),
  )
}

function focusFirst() {
  focusableItems()[0]?.focus()
}

function focusLast() {
  const list = focusableItems()
  list[list.length - 1]?.focus()
}

async function toggle() {
  open.value = !open.value
  if (open.value) {
    await nextTick()
    focusFirst()
  }
}

function close(restoreFocus = false) {
  if (!open.value) return
  open.value = false
  if (restoreFocus) triggerRef.value?.focus()
}

function onTriggerKeydown(event: KeyboardEvent) {
  if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return
  event.preventDefault()
  const shouldFocusLast = event.key === 'ArrowUp'
  if (!open.value) open.value = true
  void nextTick(() => {
    if (shouldFocusLast) focusLast()
    else focusFirst()
  })
}

function onMenuKeydown(event: KeyboardEvent) {
  const list = focusableItems()
  if (!list.length) {
    if (event.key === 'Escape') {
      event.preventDefault()
      close(true)
    }
    return
  }

  const current = list.indexOf(document.activeElement as HTMLButtonElement)
  if (event.key === 'ArrowDown') {
    event.preventDefault()
    list[(current + 1 + list.length) % list.length]?.focus()
  } else if (event.key === 'ArrowUp') {
    event.preventDefault()
    list[(current - 1 + list.length) % list.length]?.focus()
  } else if (event.key === 'Home') {
    event.preventDefault()
    list[0]?.focus()
  } else if (event.key === 'End') {
    event.preventDefault()
    list[list.length - 1]?.focus()
  } else if (event.key === 'Escape') {
    event.preventDefault()
    event.stopPropagation()
    close(true)
  } else if (event.key === 'Tab') {
    close()
  }
}

function onItemClick(item: FloatingMenuItem) {
  if (item.disabled) return
  emit('select', item)
  if (props.closeOnSelect) close(true)
}

function onDocumentPointerDown(event: PointerEvent) {
  if (!open.value || !props.closeOnOutsideClick) return
  const target = event.target as Node | null
  if (target && rootRef.value?.contains(target)) return
  close()
}

function onDocumentKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape' && open.value) close(true)
}

function bindDocumentListeners() {
  if (typeof document === 'undefined') return
  document.removeEventListener('pointerdown', onDocumentPointerDown)
  document.removeEventListener('keydown', onDocumentKeydown)
  if (!open.value) return
  document.addEventListener('pointerdown', onDocumentPointerDown)
  document.addEventListener('keydown', onDocumentKeydown)
}

watch(open, bindDocumentListeners, { immediate: true })

onBeforeUnmount(() => {
  if (typeof document === 'undefined') return
  document.removeEventListener('pointerdown', onDocumentPointerDown)
  document.removeEventListener('keydown', onDocumentKeydown)
})
</script>

<template>
  <div ref="rootRef" :class="rootClass" :style="rootStyle">
    <button
      ref="triggerRef"
      type="button"
      :class="bem('trigger')"
      :aria-label="open ? closeLabel : openLabel"
      :aria-expanded="open"
      :aria-controls="panelId"
      aria-haspopup="menu"
      @click="toggle"
      @keydown="onTriggerKeydown"
    >
      <slot name="trigger" :open="open">
        <svg
          :class="bem('trigger-icon', { open })"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="1.9"
          stroke-linecap="round"
          aria-hidden="true"
        >
          <path d="M12 5v14M5 12h14" />
        </svg>
      </slot>
    </button>

    <div
      :class="bem('panel-slot', { open })"
      :inert="!open"
      :aria-hidden="!open"
    >
      <div :class="bem('panel-clip')">
        <div
          :id="panelId"
          ref="panelRef"
          :class="bem('panel')"
          role="menu"
          :aria-label="label"
          @keydown="onMenuKeydown"
        >
          <button
            v-for="item in items"
            :key="item.value"
            type="button"
            :class="bem('item', { danger: item.danger, disabled: item.disabled })"
            role="menuitem"
            :disabled="item.disabled"
            :tabindex="open ? 0 : -1"
            @click="onItemClick(item)"
          >
            <span :class="bem('icon')" aria-hidden="true">
              <slot name="icon" :item="item">
                <span v-if="item.icon">{{ item.icon }}</span>
                <span v-else :class="bem('icon-dot')" />
              </slot>
            </span>
            <span :class="bem('text')">
              <slot name="item" :item="item">{{ item.label }}</slot>
            </span>
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.u-floating-menu {
  --u-floating-menu-width: 292px;
  --u-floating-menu-panel-origin: top right;
  --u-floating-menu-panel-closed: translateY(-4px) scale(0.97);
  position: absolute;
  z-index: 40;
  display: flex;
  flex-direction: column;
  gap: 10px;
  width: min(var(--u-floating-menu-width), calc(100% - var(--u-floating-menu-offset) * 2));
  pointer-events: none;
}

.u-floating-menu--fixed {
  position: fixed;
}

.u-floating-menu--bottom-right {
  right: var(--u-floating-menu-offset);
  bottom: var(--u-floating-menu-offset);
  flex-direction: column-reverse;
  align-items: flex-end;
  --u-floating-menu-panel-origin: bottom right;
  --u-floating-menu-panel-closed: translateY(4px) scale(0.97);
}

.u-floating-menu--bottom-left {
  left: var(--u-floating-menu-offset);
  bottom: var(--u-floating-menu-offset);
  flex-direction: column-reverse;
  align-items: flex-start;
  --u-floating-menu-panel-origin: bottom left;
  --u-floating-menu-panel-closed: translateY(4px) scale(0.97);
}

.u-floating-menu--top-right {
  top: var(--u-floating-menu-offset);
  right: var(--u-floating-menu-offset);
  align-items: flex-end;
}

.u-floating-menu--top-left {
  top: var(--u-floating-menu-offset);
  left: var(--u-floating-menu-offset);
  align-items: flex-start;
  --u-floating-menu-panel-origin: top left;
}

.u-floating-menu__trigger {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 46px;
  height: 46px;
  padding: 0;
  border: 1px solid var(--border);
  border-radius: 50%;
  background: var(--surface-strong);
  color: var(--text);
  box-shadow:
    0 10px 26px rgba(15, 23, 42, 0.14),
    0 2px 6px rgba(15, 23, 42, 0.06);
  cursor: pointer;
  pointer-events: auto;
  transition:
    transform 0.2s ease,
    box-shadow 0.2s ease,
    background-color 0.2s ease;
}

.u-floating-menu--bottom-right .u-floating-menu__trigger,
.u-floating-menu--top-right .u-floating-menu__trigger {
  margin-right: -4px;
}

.u-floating-menu--bottom-left .u-floating-menu__trigger,
.u-floating-menu--top-left .u-floating-menu__trigger {
  margin-left: -4px;
}

.u-floating-menu__trigger:hover {
  transform: translateY(-1px);
  box-shadow:
    0 14px 32px rgba(15, 23, 42, 0.18),
    0 3px 8px rgba(15, 23, 42, 0.08);
}

.u-floating-menu__trigger:active {
  transform: translateY(0) scale(0.97);
}

.u-floating-menu__trigger:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 3px;
}

.u-floating-menu__trigger-icon {
  width: 22px;
  height: 22px;
  transition: transform 0.24s cubic-bezier(0.2, 0.8, 0.2, 1);
}

.u-floating-menu__trigger-icon--open {
  transform: rotate(45deg);
}

.u-floating-menu__panel-slot {
  display: grid;
  grid-template-rows: 0fr;
  width: 100%;
  opacity: 0;
  pointer-events: none;
  transform: var(--u-floating-menu-panel-closed);
  transform-origin: var(--u-floating-menu-panel-origin);
  filter:
    drop-shadow(0 18px 24px rgba(15, 23, 42, 0.15))
    drop-shadow(0 2px 6px rgba(15, 23, 42, 0.06));
  transition:
    grid-template-rows 0.26s cubic-bezier(0.2, 0.8, 0.2, 1),
    opacity 0.18s ease,
    transform 0.26s cubic-bezier(0.2, 0.8, 0.2, 1);
}

.u-floating-menu__panel-slot--open {
  grid-template-rows: 1fr;
  opacity: 1;
  pointer-events: auto;
  transform: none;
}

.u-floating-menu__panel-clip {
  min-height: 0;
  overflow: hidden;
  border-radius: 26px;
}

.u-floating-menu__panel {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 10px 8px;
  border: 1px solid var(--border);
  border-radius: 26px;
  background: var(--surface-strong);
}

.u-floating-menu__item {
  display: flex;
  align-items: center;
  gap: 14px;
  width: 100%;
  min-height: 48px;
  padding: 10px 14px;
  border: 0;
  border-radius: 14px;
  background: transparent;
  color: var(--text);
  font: inherit;
  font-size: 15px;
  font-weight: 500;
  line-height: 1.35;
  text-align: left;
  cursor: pointer;
  transition:
    background-color 0.16s ease,
    color 0.16s ease;
}

.u-floating-menu__item:hover {
  background: var(--muted-10);
}

.u-floating-menu__item:active {
  background: var(--accent-10);
}

.u-floating-menu__item:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: -2px;
  background: var(--accent-10);
}

.u-floating-menu__icon {
  display: inline-flex;
  flex: 0 0 22px;
  align-items: center;
  justify-content: center;
  width: 22px;
  height: 22px;
  color: currentColor;
}

.u-floating-menu__icon :deep(svg) {
  width: 21px;
  height: 21px;
}

.u-floating-menu__icon-dot {
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: currentColor;
  opacity: 0.65;
}

.u-floating-menu__text {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.u-floating-menu__item--danger {
  color: var(--danger);
}

.u-floating-menu__item--danger:hover {
  background: var(--danger-10);
}

.u-floating-menu__item--danger:active,
.u-floating-menu__item--danger:focus-visible {
  background: var(--danger-10);
}

.u-floating-menu__item--disabled,
.u-floating-menu__item:disabled {
  opacity: 0.42;
  cursor: not-allowed;
}

.u-floating-menu__item--disabled:hover,
.u-floating-menu__item:disabled:hover,
.u-floating-menu__item--disabled:active,
.u-floating-menu__item:disabled:active {
  background: transparent;
}

@media (prefers-reduced-motion: reduce) {
  .u-floating-menu__trigger,
  .u-floating-menu__trigger-icon,
  .u-floating-menu__panel-slot,
  .u-floating-menu__item {
    transition: none;
  }
}
</style>
