<script setup lang="ts">
defineProps<{ link: string }>()
</script>

<template>
  <RouterLink :to="link" class="menu-item touch">
    <slot />
  </RouterLink>
</template>

<style scoped>
.menu-item {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 64px;
  padding: 8px 14px;
  border-radius: 10px;
  color: var(--text-muted);
  font-weight: 500;
  text-decoration: none;
  transition: color 0.2s ease, background-color 0.2s ease;
}

.menu-item:hover,
.menu-item.router-link-active {
  color: var(--accent);
  background: var(--accent-10);
}
</style>
