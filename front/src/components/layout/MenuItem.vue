<script setup lang="ts">
import { withDefaults } from 'vue'

withDefaults(defineProps<{
  link: string
  variant?: 'text' | 'pill'
}>(), {
  variant: 'text',
})
</script>

<template>
  <RouterLink :to="link" class="menu-item" :class="`menu-item--${variant}`">
    <slot />
  </RouterLink>
</template>

<style scoped>
.menu-item {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  height: 38px;
  padding: 0 14px;
  border-radius: 10px;
  color: var(--text-muted);
  font-size: 14px;
  font-weight: 500;
  text-decoration: none;
  white-space: nowrap;
  transition: color 0.2s ease, background-color 0.2s ease, transform 0.15s ease,
    box-shadow 0.2s ease;
}

.menu-item:hover {
  color: var(--accent);
}

.menu-item.router-link-active {
  color: var(--accent);
}

/* 纯文字项：默认白色，选中时保持白色，只改变下划线 */
.menu-item--text {
  min-width: 52px;
  color: var(--text);
}

.menu-item--text.router-link-active {
  color: var(--text);
}

.menu-item--text:hover:not(.router-link-active) {
  color: var(--accent);
}

/* 选中态：主题色下划线 */
.menu-item.router-link-active::after {
  content: '';
  position: absolute;
  right: 14px;
  bottom: 3px;
  left: 14px;
  height: 2px;
  border-radius: 2px;
  background: var(--accent);
}

/* 胶囊项：主题色实心按钮 */
.menu-item--pill {
  height: 32px;
  min-width: 64px;
  padding: 0 16px;
  border-radius: 9px;
  background: var(--accent);
  color: #fff;
  font-weight: 600;
  box-shadow: 0 3px 10px var(--accent-30);
}

.menu-item--pill:hover {
  color: #fff;
  filter: brightness(1.06);
  transform: translateY(-1px);
}

.menu-item--pill.router-link-active {
  color: #fff;
  box-shadow: 0 0 0 2px var(--accent-20), 0 4px 12px var(--accent-30);
}

.menu-item--pill.router-link-active::after {
  display: none;
}
</style>
