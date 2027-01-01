<script setup lang="ts">
import SearchBox from '@/components/layout/SearchBox.vue'

defineProps<{ title: string }>()
</script>

<template>
  <header class="bar">
    <RouterLink to="/" class="brand touch" :aria-label="title">
      <img class="logo" src="@/assets/logo.webp" alt="">
      <span class="text">{{ title }}</span>
    </RouterLink>
    <SearchBox class="bar__search hidden-xs" />
    <nav class="menu" aria-label="主导航">
      <slot />
    </nav>
  </header>
</template>

<style scoped>
.bar {
  position: sticky;
  top: 0;
  z-index: 20;
  display: flex;
  align-items: center;
  gap: 12px;
  height: var(--bar-height);
  padding: 8px 20px;
  border-bottom: 1px solid var(--border);
  background: var(--bar-bg);
  backdrop-filter: blur(16px);
}

.brand {
  display: inline-flex;
  align-items: center;
  gap: 12px;
  padding: 4px 8px;
  border-radius: 12px;
  text-decoration: none;
}

.logo {
  height: 44px;
  filter: drop-shadow(0 2px 4px rgba(48, 158, 242, 0.3));
}

.text {
  color: var(--text);
  font-size: 22px;
  font-weight: 700;
  letter-spacing: 0.5px;
}

.bar__search {
  margin-left: auto;
}

.menu {
  display: flex;
  align-items: center;
  gap: 8px;
}

@media (max-width: 768px) {
  .bar {
    gap: 8px;
    padding: 8px;
  }

  .text {
    font-size: 18px;
  }

  .logo {
    height: 36px;
  }
}
</style>
