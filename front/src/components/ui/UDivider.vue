<script setup lang="ts">
import { computed, useSlots } from 'vue'
import { createNamespace } from '@/utils/com-factory'

const props = withDefaults(defineProps<{
  text?: string
  dashed?: boolean
}>(), {
  text: '',
  dashed: false,
})

const slots = useSlots()
const bem = createNamespace('divider')
const hasText = computed(() => Boolean(props.text || slots.default))
const classes = computed(() => bem(undefined, { text: hasText.value, dashed: props.dashed }))
</script>

<template>
  <div :class="classes" role="separator" aria-orientation="horizontal">
    <span v-if="hasText" :class="bem('text')">
      <slot>{{ text }}</slot>
    </span>
  </div>
</template>

<style scoped>
.u-divider {
  display: flex;
  align-items: center;
  gap: 12px;
  margin: 14px 0;
  color: var(--text-muted);
  font-size: 12px;
}

.u-divider::before,
.u-divider::after {
  content: '';
  flex: 1;
  height: 1px;
  background: var(--border);
}

.u-divider--dashed::before,
.u-divider--dashed::after {
  height: 0;
  border-top: 1px dashed var(--border);
  background: transparent;
}

.u-divider:not(.u-divider--text)::after {
  display: none;
}

.u-divider__text {
  flex: 0 0 auto;
  color: var(--text-muted);
}
</style>
