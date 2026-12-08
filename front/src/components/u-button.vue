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
}>(), {
  size: 'medium',
  type: 'primary',
  nativeType: 'button',
  disabled: false,
  block: false,
})

const bem = createNamespace('button')
const classes = computed(() => bem(undefined, {
  [props.size]: true,
  [props.type]: true,
  block: props.block,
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
  padding: 10px 22px;
  border: 1px solid transparent;
  border-radius: 10px;
  font: inherit;
  font-weight: 600;
  line-height: 1.2;
  color: #fff;
  cursor: pointer;
  transition: transform 0.15s ease, filter 0.2s ease, box-shadow 0.2s ease, opacity 0.2s ease;
  box-shadow: 0 6px 16px rgba(48, 158, 242, 0.22);
}

.u-button:hover:not(:disabled) {
  filter: brightness(1.08);
  transform: translateY(-1px);
}

.u-button:active:not(:disabled) {
  transform: translateY(0);
}

.u-button:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.u-button:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}

.u-button--small {
  padding: 6px 12px;
  font-size: 13px;
  border-radius: 8px;
}

.u-button--large {
  padding: 14px 30px;
  font-size: 17px;
  border-radius: 12px;
}

.u-button--primary { background: var(--accent); }
.u-button--info { background: #0ea5e9; }
.u-button--success { background: #10b981; }
.u-button--warning { background: #f59e0b; color: #3b2600; }
.u-button--danger { background: #ef4444; }

.u-button--block {
  width: 100%;
}
</style>
