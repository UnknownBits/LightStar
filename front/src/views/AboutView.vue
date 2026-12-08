<script setup lang="ts">
import Card from '@/components/Card.vue'
import ULink from '@/components/u-link.vue'
</script>

<template>
  <div class="about">
    <Card title="关于 LightStar 社区" icon="💠">
      <p>LightStar 社区是一个由玩家自发维护的 Minecraft 交流平台，围绕 LightStar Server 提供资讯、指南与玩家互动空间。</p>
      <p>我们致力于为玩家提供一个友好、稳定、可持续冒险的世界，所有内容均由社区共同建设。</p>
      <template #footer>
        <p>想成为其中一员？<ULink to="/register">注册账号</ULink> 或 <ULink to="/login">登录</ULink>。</p>
      </template>
    </Card>
  </div>
</template>

<style scoped>
.about {
  display: flex;
  justify-content: center;
  padding: 24px 0;
}

.about :deep(.u-card) {
  width: min(640px, 100%);
}

.about p + p {
  margin-top: 12px;
}
</style>
