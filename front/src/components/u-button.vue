<script setup lang="ts">
import {ref} from "vue";

type size = 'small' | 'medium' | 'large';
type type = 'primary' | 'info' | 'success' | 'warning' | 'danger';
const props = defineProps<{
  size: size
  type: type
}>()
const buttonRef = ref<HTMLButtonElement>()
</script>

<template>
  <component
      ref="buttonRef"
    :class="{
      [`u-button--${size}`]:size,
      [`u-button--${type}`]:type
    }">
    <slot/>
  </component>
</template>

<style scoped>
button {
  border-radius: 10px;
  color: white;
  padding: 15px 32px;
  text-align: center;
  text-decoration: none;
  display: inline-block;
  font-size: 16px;
}
</style>