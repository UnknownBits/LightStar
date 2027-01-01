<script setup lang="ts">
import { createNamespace } from '@/utils/com-factory'

withDefaults(defineProps<{
  description?: string
  plain?: boolean
}>(), {
  plain: false,
})

const bem = createNamespace('empty')
</script>

<template>
  <div :class="bem(undefined, { plain })">
    <p><slot>{{ description }}</slot></p>
    <slot name="action" />
  </div>
</template>

<style scoped>
.u-empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 12px;
  padding: 36px 16px;
  border: 1px dashed var(--border);
  border-radius: 14px;
  color: var(--text-muted);
  font-size: 14px;
  text-align: center;
}

.u-empty--plain {
  padding: 22px 0;
  border: 0;
}
</style>
