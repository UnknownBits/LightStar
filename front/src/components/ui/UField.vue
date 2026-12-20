<script setup lang="ts">
import { createNamespace } from '@/utils/com-factory'

withDefaults(defineProps<{
  label?: string
  forId?: string
  optional?: boolean
  hint?: string
  hintAlign?: 'start' | 'end'
}>(), {
  hintAlign: 'start',
})

const bem = createNamespace('field')
</script>

<template>
  <div :class="bem()">
    <label v-if="label || $slots.label" :for="forId" :class="bem('label')">
      <slot name="label">{{ label }}</slot>
      <span v-if="optional" :class="bem('optional')">可选</span>
    </label>
    <slot />
    <small v-if="hint || $slots.hint" :class="bem('hint', { end: hintAlign === 'end' })">
      <slot name="hint">{{ hint }}</slot>
    </small>
  </div>
</template>

<style scoped>
.u-field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}

.u-field__label {
  display: inline-flex;
  align-items: baseline;
  gap: 6px;
  color: var(--text-muted);
  font-size: 12px;
  font-weight: 600;
}

.u-field__optional {
  color: var(--text-muted);
  font-size: 11px;
  font-weight: 400;
}

.u-field__hint {
  color: var(--text-muted);
  font-size: 11px;
}

.u-field__hint--end {
  align-self: flex-end;
}

.u-field :slotted(input:not([type='checkbox']):not([type='radio'])),
.u-field :slotted(select),
.u-field :slotted(textarea) {
  width: 100%;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  outline: 0;
  background: var(--surface-strong);
  color: var(--text);
  font: inherit;
  font-size: 14px;
  transition: border-color 0.2s ease, box-shadow 0.2s ease;
}

.u-field :slotted(textarea) {
  line-height: 1.7;
  resize: vertical;
}

.u-field :slotted(input:focus),
.u-field :slotted(select:focus),
.u-field :slotted(textarea:focus) {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-10);
}

.u-field :slotted(input:disabled),
.u-field :slotted(select:disabled),
.u-field :slotted(textarea:disabled) {
  opacity: 0.65;
  cursor: not-allowed;
}
</style>
