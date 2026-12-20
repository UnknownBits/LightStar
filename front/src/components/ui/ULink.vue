<script setup lang="ts">
import { computed, withDefaults } from 'vue'
import { RouterLink, type RouteLocationRaw } from 'vue-router'
import { createNamespace } from '@/utils/com-factory'

const props = withDefaults(defineProps<{
  to?: RouteLocationRaw
  href?: string
  type?: 'primary' | 'muted'
}>(), {
  type: 'primary',
})

const bem = createNamespace('link')
const classes = computed(() => bem(undefined, { [props.type]: true }))
const target = computed(() => props.href ?? '#')
</script>

<template>
  <RouterLink v-if="props.to" :to="props.to" :class="classes">
    <slot />
  </RouterLink>
  <a v-else :href="target" :class="classes">
    <slot />
  </a>
</template>

<style scoped>
.u-link {
  color: var(--accent);
  font-weight: 600;
  text-decoration: none;
  transition: color 0.2s ease;
}

.u-link:hover {
  color: var(--accent-strong);
  text-decoration: underline;
}

.u-link--muted {
  color: var(--text-muted);
}

.u-link:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
  border-radius: 4px;
}
</style>
