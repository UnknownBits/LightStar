<script setup lang="ts">
import { createNamespace } from '@/utils/com-factory'

withDefaults(defineProps<{
  title?: string
  icon?: string
}>(), {})

const bem = createNamespace('card')
</script>

<template>
  <section :class="bem()">
    <header v-if="title || $slots.head" :class="bem('head')">
      <slot name="head">
        <span v-if="icon" :class="bem('icon')" aria-hidden="true">{{ icon }}</span>
        <h3>{{ title }}</h3>
      </slot>
    </header>
    <div :class="bem('body')">
      <slot />
    </div>
    <footer v-if="$slots.footer" :class="bem('footer')">
      <slot name="footer" />
    </footer>
  </section>
</template>

<style scoped>
.u-card {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 22px;
  border: 1px solid var(--border);
  border-radius: 16px;
  background: var(--surface);
  box-shadow: var(--shadow);
  backdrop-filter: blur(14px);
  transition: transform 0.2s ease, box-shadow 0.2s ease;
}

.u-card:hover {
  transform: translateY(-3px);
}

.u-card__head {
  display: flex;
  align-items: center;
  gap: 10px;
}

.u-card__head h3 {
  font-size: 18px;
  color: var(--text);
}

.u-card__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 36px;
  height: 36px;
  border-radius: 10px;
  background: var(--accent-10);
  font-size: 20px;
}

.u-card__body {
  color: var(--text-muted);
  font-size: 14px;
}

.u-card__footer {
  margin-top: auto;
  padding-top: 12px;
  border-top: 1px solid var(--border);
  color: var(--text-muted);
  font-size: 13px;
}
</style>
