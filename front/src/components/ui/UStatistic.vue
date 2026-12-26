<script setup lang="ts">
import { createNamespace } from '@/utils/com-factory'

defineProps<{
  title: string
  value: string | number
  description?: string
}>()

const bem = createNamespace('statistic')
</script>

<template>
  <article :class="bem()">
    <span :class="bem('title')">{{ title }}</span>
    <strong :class="bem('value')">{{ value }}</strong>
    <small v-if="description || $slots.description" :class="bem('description')">
      <slot name="description">{{ description }}</slot>
    </small>
  </article>
</template>

<style scoped>
.u-statistic {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
  padding: 14px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--surface);
}

.u-statistic__title {
  color: var(--text-muted);
  font-size: 12px;
}

.u-statistic__value {
  color: var(--text);
  font-size: 24px;
  font-weight: 700;
  line-height: 1.2;
}

.u-statistic__description {
  color: var(--text-muted);
  font-size: 11px;
}
</style>
