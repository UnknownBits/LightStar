<script setup lang="ts" generic="T">
import { createNamespace } from '@/utils/com-factory'

interface TableColumn {
  key: string
  label: string
  align?: 'left' | 'center' | 'right'
  width?: string
  className?: string
}

const props = withDefaults(defineProps<{
  columns: TableColumn[]
  rows: T[]
  rowKey: string | ((row: T, index: number) => string | number)
  minWidth?: string
}>(), {
  minWidth: '',
})

const bem = createNamespace('table')

function keyOf(row: T, index: number): string | number {
  if (typeof props.rowKey === 'function') return props.rowKey(row, index)
  const value = (row as Record<string, unknown>)[props.rowKey]
  return typeof value === 'string' || typeof value === 'number' ? value : index
}

function valueOf(row: T, key: string): unknown {
  return (row as Record<string, unknown>)[key]
}

function displayValue(value: unknown): string {
  return value === null || value === undefined || value === '' ? '—' : String(value)
}
</script>

<template>
  <div :class="[bem(), 'table-scroll']">
    <table class="data-table" :style="minWidth ? { minWidth } : undefined">
      <thead>
        <tr>
          <th
            v-for="column in columns"
            :key="column.key"
            scope="col"
            :class="column.className"
            :style="{ textAlign: column.align, width: column.width }"
          >
            {{ column.label }}
          </th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="(row, index) in rows" :key="keyOf(row, index)">
          <td
            v-for="column in columns"
            :key="column.key"
            :class="column.className"
            :style="{ textAlign: column.align }"
          >
            <slot
              :name="`cell-${column.key}`"
              :row="row"
              :index="index"
              :value="valueOf(row, column.key)"
            >
              {{ displayValue(valueOf(row, column.key)) }}
            </slot>
          </td>
        </tr>
      </tbody>
    </table>
  </div>
</template>

<style scoped>
.u-table {
  min-width: 0;
}
</style>
