<script setup lang="ts">
withDefaults(defineProps<{
  id: string
  title: string
  path: string
  description?: string
  wide?: boolean
  plain?: boolean
}>(), {
  wide: false,
  plain: false,
})
</script>

<template>
  <section
    :id="id"
    class="example-block"
    :class="{
      'example-block--wide': wide,
      'example-block--plain': plain,
    }"
  >
    <header class="example-block__head">
      <div class="example-block__title">
        <h3>{{ title }}</h3>
        <code>{{ path }}</code>
      </div>
      <p v-if="description" class="example-block__desc">{{ description }}</p>
    </header>
    <div class="example-block__body">
      <slot />
    </div>
  </section>
</template>

<style scoped>
.example-block {
  display: flex;
  flex-direction: column;
  gap: 14px;
  min-width: 0;
  padding: 16px 18px 18px;
  border: 1px solid var(--border);
  border-radius: 16px;
  background: var(--surface);
  box-shadow: var(--shadow);
  backdrop-filter: blur(14px);
  scroll-margin-top: 84px;
}

.example-block--wide {
  grid-column: 1 / -1;
}

.example-block--plain {
  padding: 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  box-shadow: none;
  backdrop-filter: none;
}

.example-block__head {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.example-block__title {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 8px;
}

.example-block__title h3 {
  color: var(--text);
  font-size: 16px;
  font-weight: 600;
}

.example-block__title code {
  padding: 2px 7px;
  border-radius: 6px;
  background: var(--muted-10);
  color: var(--text-muted);
  font-size: 11px;
  white-space: nowrap;
}

.example-block__desc {
  color: var(--text-muted);
  font-size: 12px;
  line-height: 1.6;
}

.example-block__body {
  min-width: 0;
}

.example-block--plain .example-block__head {
  padding: 0 2px;
}
</style>
