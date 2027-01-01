<script setup lang="ts">
import { computed } from 'vue'
import { RouterLink, type RouteLocationRaw } from 'vue-router'
import { createNamespace } from '@/utils/com-factory'
import type { BadgeTone } from '@/utils/ui'

const props = withDefaults(defineProps<{
  tone?: BadgeTone
  to?: RouteLocationRaw
}>(), {
  tone: 'accent',
})

const bem = createNamespace('badge')
const classes = computed(() => bem(undefined, { [props.tone]: true }))
</script>

<template>
  <RouterLink v-if="to" :to="to" :class="classes">
    <slot />
  </RouterLink>
  <span v-else :class="classes">
    <slot />
  </span>
</template>

<style scoped>
.u-badge {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 9px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 600;
  white-space: nowrap;
  text-decoration: none;
}

.u-badge--accent {
  background: var(--accent-10);
  color: var(--accent);
}

.u-badge--success {
  background: var(--success-10);
  color: var(--success);
}

.u-badge--warning {
  background: var(--warning-10);
  color: var(--warning);
}

.u-badge--danger {
  background: var(--danger-10);
  color: var(--danger);
}

.u-badge--neutral {
  background: var(--muted-10);
  color: var(--text-muted);
}
</style>
