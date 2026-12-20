<script setup lang="ts">
withDefaults(defineProps<{
  text?: string
}>(), {
  text: '正在加载…',
})
</script>

<template>
  <div class="u-loading" role="status" aria-live="polite">{{ text }}</div>
</template>

<style scoped>
.u-loading {
  padding: 24px 0;
  color: var(--text-muted);
  font-size: 14px;
  text-align: center;
}
</style>
