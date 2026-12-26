<script setup lang="ts">
import { onBeforeUnmount, watch } from 'vue'
import { createNamespace } from '@/utils/com-factory'

const props = withDefaults(defineProps<{
  open: boolean
  title: string
  subtitle?: string
  dismissible?: boolean
}>(), {
  subtitle: '',
  dismissible: true,
})

const emit = defineEmits<{ close: [] }>()
const bem = createNamespace('drawer')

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
    <div v-if="open" :class="bem('root')">
      <div :class="bem('mask')" @click="close" />
      <aside
        :class="bem('panel')"
        role="dialog"
        aria-modal="true"
        :aria-label="title"
      >
        <header :class="bem('head')">
          <div>
            <h2>{{ title }}</h2>
            <p v-if="subtitle || $slots.subtitle" :class="bem('subtitle')">
              <slot name="subtitle">{{ subtitle }}</slot>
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
        <div :class="bem('body')" tabindex="-1">
          <slot />
        </div>
        <footer v-if="$slots.footer" :class="bem('footer')">
          <slot name="footer" />
        </footer>
      </aside>
    </div>
  </Teleport>
</template>

<style scoped>
.u-drawer__root {
  position: fixed;
  inset: 0;
  z-index: 50;
}

.u-drawer__mask {
  position: absolute;
  inset: 0;
  background: rgba(0, 0, 0, 0.55);
  backdrop-filter: blur(2px);
}

.u-drawer__panel {
  position: absolute;
  top: 0;
  right: 0;
  bottom: 0;
  width: min(460px, 100vw);
  display: flex;
  flex-direction: column;
  border-left: 1px solid var(--border);
  background: var(--surface-strong);
  box-shadow: -12px 0 40px rgba(0, 0, 0, 0.3);
}

.u-drawer__head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  padding: 20px;
  border-bottom: 1px solid var(--border);
}

.u-drawer__head h2 {
  font-size: 20px;
}

.u-drawer__subtitle {
  margin-top: 2px;
  font-size: 12px;
  overflow-wrap: anywhere;
}

.u-drawer__close {
  border: 0;
  background: transparent;
  color: var(--text-muted);
  font-size: 28px;
  line-height: 1;
  cursor: pointer;
}

.u-drawer__close:hover {
  color: var(--text);
}

.u-drawer__body {
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 16px;
  padding: 20px;
  overflow-y: auto;
}

.u-drawer__footer {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
  padding: 16px 20px;
  border-top: 1px solid var(--border);
  background: var(--surface-strong);
}
</style>
