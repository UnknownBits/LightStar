<script setup lang="ts">
import { ref } from 'vue'
import UInput from '@/components/ui/UInput.vue'

const emit = defineEmits<{ search: [value: string] }>()
const keyword = ref('')

function submit() {
  emit('search', keyword.value.trim())
}
</script>

<template>
  <form class="search" role="search" @submit.prevent="submit">
    <UInput
      v-model="keyword"
      class="search__input"
      type="search"
      placeholder="搜索社区内容…"
      aria-label="搜索社区内容"
    >
      <template #suffix>
        <button class="search__button" type="submit" aria-label="搜索">
          <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true">
            <circle cx="11" cy="11" r="7" fill="none" stroke="currentColor" stroke-width="2"/>
            <path d="m16.5 16.5 4 4" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>
          </svg>
        </button>
      </template>
    </UInput>
  </form>
</template>

<style scoped>
.search {
  width: min(320px, 36vw);
}

.search__input {
  width: 100%;
  padding: 0 6px 0 14px;
  gap: 4px;
  border-radius: 999px;
  background: var(--surface);
}

.search__input :deep(.u-input__control) {
  height: 36px;
  padding: 0;
  font-size: 14px;
}

.search__button {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  border: 0;
  border-radius: 50%;
  color: var(--accent);
  background: var(--accent-10);
  cursor: pointer;
  transition: background-color 0.2s ease;
}

.search__button:hover {
  background: var(--accent-20);
}
</style>
