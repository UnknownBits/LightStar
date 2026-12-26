<script setup lang="ts">
import { computed } from 'vue'
import { createNamespace } from '@/utils/com-factory'

interface DescriptionItem {
  key?: string
  label: string
  value?: string | number | null
}

const props = withDefaults(defineProps<{
  items: DescriptionItem[]
  layout?: 'horizontal' | 'vertical'
  bordered?: boolean
}>(), {
  layout: 'horizontal',
  bordered: false,
})

const bem = createNamespace('descriptions')
const classes = computed(() => bem(undefined, {
  [props.layout]: true,
  bordered: props.bordered,
}))

function itemKey(item: DescriptionItem, index: number): string {
  return item.key ?? String(index)
}

function display(value: DescriptionItem['value']): string {
  return value === null || value === undefined || value === '' ? '—' : String(value)
}
</script>

<template>
  <dl :class="classes">
    <div
      v-for="(item, index) in items"
      :key="itemKey(item, index)"
      :class="bem('item')"
    >
      <dt :class="bem('label')">{{ item.label }}</dt>
      <dd :class="bem('value')">
        <slot :name="`value-${itemKey(item, index)}`" :item="item">
          {{ display(item.value) }}
        </slot>
      </dd>
    </div>
  </dl>
</template>

<style scoped>
.u-descriptions {
  display: flex;
  flex-direction: column;
  margin: 0;
}

.u-descriptions--horizontal .u-descriptions__item {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  font-size: 13px;
}

.u-descriptions--horizontal:not(.u-descriptions--bordered) {
  gap: 12px;
}

.u-descriptions--bordered .u-descriptions__item {
  padding: 10px 0;
  border-bottom: 1px solid var(--border);
}

.u-descriptions--bordered .u-descriptions__item:last-child {
  border-bottom: 0;
}

.u-descriptions__label {
  flex: 0 0 auto;
  color: var(--text-muted);
}

.u-descriptions__value {
  min-width: 0;
  margin: 0;
  color: var(--text);
  font-weight: 600;
  text-align: right;
  overflow-wrap: anywhere;
}

.u-descriptions--vertical {
  gap: 8px;
}

.u-descriptions--vertical .u-descriptions__item {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.u-descriptions--vertical .u-descriptions__label {
  font-size: 12px;
}

.u-descriptions--vertical .u-descriptions__value {
  font-size: 13px;
  font-weight: 500;
  text-align: left;
}
</style>
