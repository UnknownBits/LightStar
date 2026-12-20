<script setup lang="ts">
import Card from '@/components/ui/Card.vue'
import ULink from '@/components/ui/ULink.vue'
</script>

<template>
  <div class="not-found">
    <Card title="页面不存在" icon="🧭">
      <p>抱歉，没有找到你访问的页面。</p>
      <p><ULink to="/">返回首页</ULink></p>
    </Card>
  </div>
</template>

<style scoped>
.not-found {
  display: flex;
  justify-content: center;
  padding: 60px 0;
}

.not-found :deep(.u-card) {
  width: min(420px, 100%);
  text-align: center;
}
</style>
