<script setup lang="ts">
import { createNamespace } from '@/utils/com-factory'

withDefaults(defineProps<{
  disabled?: boolean
}>(), {
  disabled: false,
})

const [model] = defineModel<string>()
const bem = createNamespace('textarea')
</script>

<template>
  <textarea
    v-model="model"
    :class="bem(undefined, { disabled })"
    :disabled="disabled"
  />
</template>

<style scoped>
.u-textarea {
  width: 100%;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  outline: 0;
  background: var(--surface-strong);
  color: var(--text);
  font: inherit;
  font-size: 14px;
  line-height: 1.7;
  resize: vertical;
  transition: border-color 0.2s ease, box-shadow 0.2s ease;
}

.u-textarea::placeholder {
  color: var(--text-muted);
}

.u-textarea:focus {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-10);
}

.u-textarea:disabled {
  opacity: 0.65;
  cursor: not-allowed;
}
</style>
