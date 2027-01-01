<script setup lang="ts">
import { computed, useAttrs, useSlots } from 'vue'
import { createNamespace } from '@/utils/com-factory'

defineOptions({ inheritAttrs: false })

const props = withDefaults(defineProps<{
  size?: 'small' | 'medium'
  disabled?: boolean
  type?: string
}>(), {
  size: 'medium',
  disabled: false,
  type: 'text',
})

const [model, modifiers] = defineModel<string | number>({
  set(value) {
    if (value === '' || value === null || value === undefined) return ''
    if (modifiers?.number || props.type === 'number') {
      const parsed = Number(value)
      return Number.isNaN(parsed) ? value : parsed
    }
    return value
  },
})

const attrs = useAttrs()
const slots = useSlots()
const bem = createNamespace('input')

const inputAttrs = computed(() => {
  const { class: _class, style: _style, ...rest } = attrs
  return rest
})
const wrapperClass = computed(() => [
  bem(undefined, {
    small: props.size === 'small',
    disabled: props.disabled,
    'has-prefix': Boolean(slots.prefix),
    'has-suffix': Boolean(slots.suffix),
  }),
  attrs.class,
])
</script>

<template>
  <span :class="wrapperClass" :style="attrs.style as any">
    <span v-if="$slots.prefix" :class="bem('prefix')"><slot name="prefix" /></span>
    <input
      v-bind="inputAttrs"
      v-model="model"
      :class="bem('control')"
      :type="type"
      :disabled="disabled"
    >
    <span v-if="$slots.suffix" :class="bem('suffix')"><slot name="suffix" /></span>
  </span>
</template>

<style scoped>
.u-input {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  padding: 0 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--surface-strong);
  color: var(--text);
  font: inherit;
  transition: border-color 0.2s ease, box-shadow 0.2s ease;
}

.u-input:focus-within {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-10);
}

.u-input--disabled {
  opacity: 0.65;
  cursor: not-allowed;
}

.u-input__control {
  flex: 1;
  width: 100%;
  min-width: 0;
  padding: 10px 0;
  border: 0;
  outline: 0;
  background: transparent;
  color: var(--text);
  font: inherit;
  font-size: 14px;
}

.u-input__control::placeholder {
  color: var(--text-muted);
}

.u-input__control:disabled {
  cursor: not-allowed;
}

.u-input__prefix,
.u-input__suffix {
  display: inline-flex;
  align-items: center;
  flex: 0 0 auto;
  color: var(--text-muted);
}

.u-input--small {
  padding: 0 10px;
  border-radius: 8px;
}

.u-input--small .u-input__control {
  height: 32px;
  padding: 0;
  font-size: 13px;
}
</style>
