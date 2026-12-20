<script setup lang="ts">
import { computed } from 'vue'
import { RouterView, useRoute } from 'vue-router'
import MenuItem from '@/components/layout/MenuItem.vue'
import Bar from '@/components/layout/Bar.vue'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
const route = useRoute()
const isConsole = computed(() => route.name === 'console')
</script>

<template>
  <Bar title="LightStar">
    <menu-item link="/">主页</menu-item>
    <menu-item link="/posts">帖子</menu-item>
    <menu-item v-if="!auth.isAuthenticated" link="/auth/login">登录</menu-item>
    <menu-item v-if="!auth.isAuthenticated" link="/register" variant="pill">注册</menu-item>
    <menu-item v-if="auth.isAuthenticated" link="/user">我的主页</menu-item>
    <menu-item v-if="auth.isAuthenticated" link="/account">账户</menu-item>
    <menu-item v-if="auth.isAuthenticated" link="/console" variant="pill">控制台</menu-item>
  </Bar>

  <main class="layout__content" :class="{ 'layout__content--flush': isConsole }">
    <RouterView />
  </main>

  <footer class="footer">
    <p>
      “Minecraft”以及“我的世界”为 Mojang Synergies AB 的商标，本站与 Mojang 以及 Microsoft 没有从属关系。
      © 2023 - 2025 UnknownBits · 由 LightStar Server 强力驱动。
    </p>
  </footer>
</template>

<style scoped>
.layout__content {
  flex: 1;
  width: min(1120px, 100%);
  margin: 0 auto;
  padding: 28px 16px 48px;
}

/* 控制台需要贴左的侧边栏，去掉外层宽度与内边距限制 */
.layout__content--flush {
  width: 100%;
  max-width: none;
  padding: 0;
}

.footer {
  padding: 20px 16px;
  border-top: 1px solid var(--border);
  background: var(--bar-bg);
  backdrop-filter: blur(16px);
  text-align: center;
}

.footer p {
  font-size: 12px;
  color: var(--text-muted);
}
</style>
