<script setup lang="ts" generic="T extends string">
import { createNamespace } from '@/utils/com-factory'

const props = defineProps<{
  modelValue: T
  options: Array<{ value: T; label: string }>
}>()

const emit = defineEmits<{
  'update:modelValue': [value: T]
}>()

const bem = createNamespace('segmented')

function select(value: T) {
  if (value !== props.modelValue) emit('update:modelValue', value)
}
</script>

<template>
  <div :class="bem()" role="group">
    <button
      v-for="option in options"
      :key="option.value"
      type="button"
      :class="bem('item', { active: modelValue === option.value })"
      :aria-pressed="modelValue === option.value"
      @click="select(option.value)"
    >
      {{ option.label }}
    </button>
  </div>
</template>

<style scoped>
.u-segmented {
  display: inline-flex;
  gap: 4px;
  padding: 3px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--surface);
}

.u-segmented__item {
  padding: 5px 12px;
  border: 0;
  border-radius: 7px;
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: 13px;
  white-space: nowrap;
  cursor: pointer;
  transition: background-color 0.2s ease, color 0.2s ease;
}

.u-segmented__item:hover {
  color: var(--accent);
}

.u-segmented__item--active,
.u-segmented__item--active:hover {
  background: var(--accent);
  color: #fff;
  font-weight: 600;
}
</style>
