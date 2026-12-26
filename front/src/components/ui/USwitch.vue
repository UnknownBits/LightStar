<script setup lang="ts">
import { computed } from 'vue'
import { createNamespace } from '@/utils/com-factory'

const props = withDefaults(defineProps<{
  checkedLabel?: string
  uncheckedLabel?: string
  disabled?: boolean
}>(), {
  checkedLabel: '',
  uncheckedLabel: '',
  disabled: false,
})

const [model] = defineModel<boolean>({ default: false })
const bem = createNamespace('switch')

const label = computed(() => (model.value ? props.checkedLabel : props.uncheckedLabel))
const hasLabel = computed(() => Boolean(label.value))
const classes = computed(() => bem(undefined, {
  checked: Boolean(model.value),
  disabled: props.disabled,
}))

function toggle() {
  if (props.disabled) return
  model.value = !model.value
}
</script>

<template>
  <button
    type="button"
    role="switch"
    :aria-checked="Boolean(model)"
    :class="classes"
    :disabled="disabled"
    @click="toggle"
  >
    <span :class="bem('track')" aria-hidden="true">
      <span :class="bem('thumb')" />
    </span>
    <span v-if="hasLabel || $slots.default" :class="bem('label')">
      <slot :checked="Boolean(model)">{{ label }}</slot>
    </span>
  </button>
</template>

<style scoped>
.u-switch {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--text);
  font: inherit;
  font-size: 13px;
  font-weight: 500;
  cursor: pointer;
}

.u-switch:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 3px;
  border-radius: 999px;
}

.u-switch__track {
  position: relative;
  display: inline-flex;
  align-items: center;
  width: 36px;
  height: 20px;
  padding: 2px;
  border-radius: 999px;
  background: var(--muted-10);
  transition: background-color 0.2s ease;
}

.u-switch__thumb {
  width: 16px;
  height: 16px;
  border-radius: 50%;
  background: #fff;
  box-shadow: 0 1px 3px rgba(15, 23, 42, 0.25);
  transition: transform 0.2s ease;
}

.u-switch--checked .u-switch__track {
  background: var(--accent);
}

.u-switch--checked .u-switch__thumb {
  transform: translateX(16px);
}

.u-switch:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}
</style>
