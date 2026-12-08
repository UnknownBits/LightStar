<script setup lang="ts">
import { computed, withDefaults } from 'vue'
import { createNamespace } from '@/utils/com-factory'

type ButtonSize = 'small' | 'medium' | 'large'
type ButtonType = 'primary' | 'info' | 'success' | 'warning' | 'danger'

const props = withDefaults(defineProps<{
  size?: ButtonSize
  type?: ButtonType
  nativeType?: 'button' | 'submit' | 'reset'
  disabled?: boolean
  block?: boolean
  outline?: boolean
}>(), {
  size: 'medium',
  type: 'primary',
  nativeType: 'button',
  disabled: false,
  block: false,
  outline: false,
})

const bem = createNamespace('button')
const classes = computed(() => bem(undefined, {
  [props.size]: true,
  [props.type]: true,
  block: props.block,
  outline: props.outline,
  disabled: props.disabled,
}))
</script>

<template>
  <button :class="classes" :type="nativeType" :disabled="disabled">
    <slot />
  </button>
</template>

<style scoped>
.u-button {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  height: 42px;
  padding: 0 20px;
  border: 1px solid transparent;
  border-radius: 10px;
  font: inherit;
  font-size: 14px;
  font-weight: 600;
  line-height: 1;
  color: #fff;
  cursor: pointer;
  transition: background-color 0.2s ease, border-color 0.2s ease, color 0.2s ease,
    transform 0.15s ease, box-shadow 0.2s ease, opacity 0.2s ease;
  box-shadow: 0 4px 12px rgba(48, 158, 242, 0.18);
}

.u-button:hover:not(:disabled) {
  transform: translateY(-1px);
  filter: brightness(1.06);
}

.u-button:active:not(:disabled) {
  transform: translateY(0);
  box-shadow: none;
}

.u-button:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.u-button:disabled {
  opacity: 0.55;
  cursor: not-allowed;
  transform: none;
}

.u-button--small {
  height: 34px;
  padding: 0 14px;
  border-radius: 8px;
  font-size: 13px;
}

.u-button--large {
  height: 46px;
  padding: 0 24px;
  border-radius: 10px;
  font-size: 15px;
}

.u-button--primary { background: var(--accent); }
.u-button--info { background: #0ea5e9; }
.u-button--success { background: #10b981; }
.u-button--warning { background: #f59e0b; color: #3b2600; }
.u-button--danger { background: #ef4444; }

.u-button--outline {
  background: transparent;
  border-color: var(--accent);
  color: var(--accent);
  box-shadow: none;
}

.u-button--outline:hover:not(:disabled) {
  background: var(--accent-10);
  filter: none;
}

.u-button--outline.u-button--danger {
  border-color: #ef4444;
  color: #ef4444;
}

.u-button--outline.u-button--danger:hover:not(:disabled) {
  background: rgba(239, 68, 68, 0.12);
}

.u-button--block {
  width: 100%;
}
</style>
