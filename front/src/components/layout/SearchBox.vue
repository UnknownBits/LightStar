<script setup lang="ts">
import { ref } from 'vue'

const emit = defineEmits<{ search: [value: string] }>()
const keyword = ref('')

function submit() {
  emit('search', keyword.value.trim())
}
</script>

<template>
  <form class="search" role="search" @submit.prevent="submit">
    <input
      v-model="keyword"
      class="search__input"
      type="search"
      placeholder="搜索社区内容…"
      aria-label="搜索社区内容"
    >
    <button class="search__button" type="submit" aria-label="搜索">
      <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true">
        <circle cx="11" cy="11" r="7" fill="none" stroke="currentColor" stroke-width="2"/>
        <path d="m16.5 16.5 4 4" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>
      </svg>
    </button>
  </form>
</template>

<style scoped>
.search {
  display: flex;
  align-items: center;
  gap: 4px;
  width: min(320px, 36vw);
  height: 38px;
  padding: 0 6px 0 14px;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: var(--surface);
  transition: border-color 0.2s ease, box-shadow 0.2s ease;
}

.search:focus-within {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-10);
}

.search__input {
  flex: 1;
  min-width: 0;
  border: 0;
  outline: 0;
  background: transparent;
  color: var(--text);
  font: inherit;
  font-size: 14px;
}

.search__input::placeholder {
  color: var(--text-muted);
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
