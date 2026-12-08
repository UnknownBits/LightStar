<script setup lang="ts">
import { computed, withDefaults } from 'vue'

const props = withDefaults(defineProps<{
  src?: string
  height?: string
  width?: string
}>(), {
  src: '',
  height: '100%',
  width: '100%',
})

const style = computed(() => ({
  width: props.width,
  height: props.height,
  backgroundImage: props.src ? `url("${props.src}")` : 'none',
}))
</script>

<template>
  <div class="img" :style="style" role="img" />
</template>

<style scoped>
.img {
  display: block;
  background-repeat: no-repeat;
  background-position: center;
  background-size: contain;
}
</style>
