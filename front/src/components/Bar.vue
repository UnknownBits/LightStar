<script setup lang="ts">
import SearchBox from "@/components/SearchBox.vue";

interface Props {
  title: string
  bar?: number
}

const props = defineProps<Props>();
</script>

<template>
  <header class="bar">
    <div class="title touch" tabindex="0">
      <img class="logo" src="@/assets/logo.webp" alt=""/>
      <div class="text">{{ title }}</div>
    </div>
    <SearchBox></SearchBox>
    <div class="menu">
      <slot/>
    </div>
  </header>
</template>

<style scoped>
.bar{
  height: 64px;
  padding: 0 8px;
  display: flex;
  align-items: center;
  backdrop-filter: blur(15px);
}

.title {
  display: flex;
  padding: 0 8px;
  margin: 4px 8px;
  align-items: center;
}

.logo {
  display: flex;
  height: 48px;
  padding-right: 16px;
}

.text {
  font-weight: bolder;
  font-size: 24px;
  color: rgba(150, 83, 83, 1);
}

.menu{
  display: flex;
  flex: auto;
  justify-content: flex-end;
  align-items: center;
}
</style>