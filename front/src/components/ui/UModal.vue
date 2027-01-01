<script setup lang="ts">
import { onBeforeUnmount, watch } from 'vue'
import { createNamespace } from '@/utils/com-factory'

const props = withDefaults(defineProps<{
  open: boolean
  title: string
  description?: string
  role?: 'dialog' | 'alertdialog'
  size?: 'small' | 'medium'
  dismissible?: boolean
}>(), {
  description: '',
  role: 'dialog',
  size: 'small',
  dismissible: true,
})

const emit = defineEmits<{ close: [] }>()
const bem = createNamespace('modal')

function close() {
  if (props.dismissible) emit('close')
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') close()
}

watch(
  () => props.open,
  (open) => {
    if (typeof document === 'undefined') return
    if (open) document.addEventListener('keydown', onKeydown)
    else document.removeEventListener('keydown', onKeydown)
  },
  { immediate: true },
)

onBeforeUnmount(() => {
  if (typeof document !== 'undefined') document.removeEventListener('keydown', onKeydown)
})
</script>

<template>
  <Teleport to="body">
    <div v-if="open" :class="bem('root')" @click.self="close">
      <div
        :class="bem('dialog', { [size]: true })"
        :role="role"
        aria-modal="true"
        :aria-label="title"
      >
        <header :class="bem('head')">
          <div>
            <h3>{{ title }}</h3>
            <p v-if="description || $slots.description" :class="bem('description')">
              <slot name="description">{{ description }}</slot>
            </p>
          </div>
          <button
            v-if="dismissible"
            type="button"
            :class="bem('close')"
            aria-label="关闭"
            @click="emit('close')"
          >
            ×
          </button>
        </header>
        <div :class="bem('body')">
          <slot />
        </div>
        <footer v-if="$slots.footer" :class="bem('footer')">
          <slot name="footer" />
        </footer>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.u-modal__root {
  position: fixed;
  inset: 0;
  z-index: 60;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 16px;
  background: rgba(0, 0, 0, 0.6);
}

.u-modal__dialog {
  width: min(400px, 100%);
  max-height: calc(100vh - 32px);
  overflow-y: auto;
  padding: 20px;
  border: 1px solid var(--border);
  border-radius: 14px;
  background: var(--surface-strong);
  box-shadow: 0 18px 48px rgba(0, 0, 0, 0.28);
}

.u-modal__dialog--medium {
  width: min(640px, 100%);
}

.u-modal__head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  margin-bottom: 10px;
}

.u-modal__head h3 {
  font-size: 16px;
}

.u-modal__description {
  margin-top: 4px;
  font-size: 12px;
}

.u-modal__close {
  border: 0;
  background: transparent;
  color: var(--text-muted);
  font-size: 24px;
  line-height: 1;
  cursor: pointer;
}

.u-modal__close:hover {
  color: var(--text);
}

.u-modal__body {
  color: var(--text-muted);
  font-size: 13px;
  line-height: 1.6;
}

.u-modal__footer {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 18px;
}
</style>
