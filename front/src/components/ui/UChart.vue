<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { EChartsCoreOption, EChartsType } from 'echarts/core'
import { echarts } from '@/utils/echarts'

const props = withDefaults(defineProps<{
  option: EChartsCoreOption
  height?: string
  ariaLabel?: string
}>(), {
  height: '100%',
  ariaLabel: '数据图表',
})

const container = ref<HTMLDivElement | null>(null)
let chart: EChartsType | null = null
let observer: ResizeObserver | null = null

function render() {
  if (!chart) return
  chart.setOption(props.option, { notMerge: true })
}

onMounted(() => {
  if (!container.value) return
  chart = echarts.init(container.value, undefined, { renderer: 'canvas' })
  render()
  observer = typeof ResizeObserver === 'function' ? new ResizeObserver(() => chart?.resize()) : null
  observer?.observe(container.value)
})

watch(() => props.option, render, { deep: true })

onBeforeUnmount(() => {
  observer?.disconnect()
  observer = null
  chart?.dispose()
  chart = null
})
</script>

<template>
  <div
    ref="container"
    class="u-chart"
    :style="{ height }"
    role="img"
    :aria-label="ariaLabel"
  />
</template>

<style scoped>
.u-chart {
  width: 100%;
  min-height: 40px;
}
</style>
