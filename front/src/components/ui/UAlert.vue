<script setup lang="ts">
import { computed } from 'vue'
import { createNamespace } from '@/utils/com-factory'

type AlertVariant = 'info' | 'error' | 'warning' | 'success'

const props = withDefaults(defineProps<{
  variant?: AlertVariant
  role?: string
}>(), {
  variant: 'info',
})

const bem = createNamespace('alert')
const classes = computed(() => bem(undefined, { [props.variant]: true }))
const resolvedRole = computed(
  () => props.role ?? (props.variant === 'error' ? 'alert' : 'status'),
)
</script>

<template>
  <div :class="classes" :role="resolvedRole">
    <div :class="bem('body')">
      <slot />
    </div>
    <div v-if="$slots.action" :class="bem('action')">
      <slot name="action" />
    </div>
  </div>
</template>

<style scoped>
.u-alert {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 14px;
  border-radius: 10px;
  font-size: 13px;
  line-height: 1.6;
}

.u-alert__body {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}

.u-alert__action {
  flex: 0 0 auto;
}

.u-alert--info {
  background: var(--accent-10);
  color: var(--accent);
}

.u-alert--error {
  background: var(--danger-10);
  color: var(--danger);
}

.u-alert--warning {
  background: var(--warning-10);
  color: var(--warning);
}

.u-alert--success {
  background: var(--success-10);
  color: var(--success);
}
</style>
