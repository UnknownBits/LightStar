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
  min-width: 64px;
  padding: 8px 14px;
  border-radius: 10px;
  color: var(--text-muted);
  font-weight: 500;
  text-decoration: none;
  transition: color 0.2s ease, background-color 0.2s ease, transform 0.15s ease, box-shadow 0.2s ease;
}

.menu-item:hover,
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

/* 纯文字项：模仿参考图中的“登录” */
.menu-item--text {
  min-width: 48px;
  padding: 8px 10px;
}

/* 胶囊项：模仿参考图中的“注册”，白色改为主题色 */
.menu-item--pill {
  padding: 8px 18px;
  background: var(--accent);
  color: #fff;
  font-weight: 600;
  box-shadow: 0 4px 12px var(--accent-30);
}

.menu-item--pill:hover {
  color: #fff;
  filter: brightness(1.08);
  transform: translateY(-1px);
}

.menu-item--pill.router-link-active {
  color: #fff;
  box-shadow: 0 0 0 3px var(--accent-30);
}

.menu-item--pill.router-link-active::after {
  display: none;
}
</style>
