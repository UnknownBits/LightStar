<script setup lang="ts">
defineProps<{ link: string }>()
</script>

<template>
  <RouterLink :to="link" class="menu-item">
    <slot />
  </RouterLink>
</template>

<style scoped>
.menu-item {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 64px;
  padding: 8px 14px;
  border-radius: 10px;
  color: var(--text-muted);
  font-weight: 500;
  text-decoration: none;
  transition: color 0.2s ease;
}

.menu-item:hover {
  color: var(--accent);
}

.menu-item.router-link-active {
  color: var(--accent);
}

.menu-item.router-link-active::after {
  content: '';
  position: absolute;
  right: 14px;
  bottom: 2px;
  left: 14px;
  height: 2px;
  border-radius: 2px;
  background: var(--accent);
}
</style>
