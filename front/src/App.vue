<script setup lang="ts">
import { computed, watch } from 'vue'
import { RouterView, useRoute } from 'vue-router'
import MenuItem from '@/components/layout/MenuItem.vue'
import Bar from '@/components/layout/Bar.vue'
import SiteFooter from '@/components/layout/SiteFooter.vue'
import { useAuthStore } from '@/stores/auth'
import { useFriendsStore } from '@/stores/friends'

const auth = useAuthStore()
const friends = useFriendsStore()
const route = useRoute()
const isConsoleLayout = computed(() => route.meta.layout === 'console')

watch(
  () => [auth.user?.id, auth.can('friend:manage')],
  () => {
    if (auth.isAuthenticated && auth.can('friend:manage')) void friends.refreshSummary()
    else friends.clear()
  },
  { immediate: true },
)
</script>

<template>
  <Bar title="LightStar">
    <menu-item link="/">主页</menu-item>
    <menu-item link="/posts">帖子</menu-item>
    <menu-item v-if="auth.isAuthenticated && auth.can('friend:manage')" link="/friends">
      好友
      <span v-if="friends.incomingCount > 0" class="nav-badge">{{ friends.incomingCount }}</span>
    </menu-item>
    <menu-item v-if="!auth.isAuthenticated" link="/auth/login">登录</menu-item>
    <menu-item v-if="!auth.isAuthenticated" link="/register" variant="pill">注册</menu-item>
    <menu-item v-if="auth.isAuthenticated" link="/user">我的主页</menu-item>
    <menu-item v-if="auth.isAuthenticated" link="/account">账户</menu-item>
    <menu-item v-if="auth.isAuthenticated" link="/console" variant="pill">控制台</menu-item>
  </Bar>

  <main
    class="layout__content"
    :class="{ 'layout__content--flush': isConsoleLayout }"
  >
    <RouterView />
  </main>

  <SiteFooter v-if="!isConsoleLayout" />
</template>

<style scoped>
.layout__content {
  flex: 1;
  width: min(1120px, 100%);
  margin: 0 auto;
  padding: 28px 16px 48px;
}

/* 控制台需要贴左的侧边栏，去掉外层宽度与内边距限制；页脚由控制台右侧内容列自行渲染 */
.layout__content--flush {
  width: 100%;
  max-width: none;
  padding: 0;
}

.nav-badge {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 17px;
  height: 17px;
  margin-left: 4px;
  padding: 0 5px;
  border-radius: 999px;
  background: var(--danger);
  color: #fff;
  font-size: 10px;
  font-weight: 700;
  line-height: 1;
}
</style>
