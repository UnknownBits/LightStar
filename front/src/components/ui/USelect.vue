<script setup lang="ts">
import { computed } from 'vue'
import { createNamespace } from '@/utils/com-factory'

const props = withDefaults(defineProps<{
  size?: 'small' | 'medium'
  disabled?: boolean
}>(), {
  size: 'medium',
  disabled: false,
})

const [model] = defineModel<string>()
const bem = createNamespace('select')
const classes = computed(() => bem(undefined, {
  small: props.size === 'small',
  disabled: props.disabled,
}))
</script>

<template>
  <select
    v-model="model"
    :class="classes"
    :disabled="disabled"
  >
    <slot />
  </select>
</template>

<style scoped>
.u-select {
  min-width: 0;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--surface-strong);
  color: var(--text);
  font: inherit;
  font-size: 14px;
  outline: 0;
  cursor: pointer;
  transition: border-color 0.2s ease, box-shadow 0.2s ease;
}

.u-select:focus {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-10);
}

.u-select--small {
  height: 34px;
  padding: 0 10px;
  border-radius: 8px;
  font-size: 13px;
}

.u-select:disabled {
  opacity: 0.65;
  cursor: not-allowed;
}
</style>
