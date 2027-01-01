<script setup lang="ts">
import { computed } from 'vue'
import type { EChartsCoreOption } from 'echarts/core'
import UChart from '@/components/ui/UChart.vue'

type StatTone = 'green' | 'teal' | 'blue' | 'amber'
type ChangeTone = 'positive' | 'negative' | 'neutral'
type StatIcon = 'users' | 'user-plus' | 'shield' | 'activity'

const props = withDefaults(defineProps<{
  title: string
  value: string | number
  change?: string
  changeLabel?: string
  changeTone?: ChangeTone
  hint?: string
  tone?: StatTone
  icon?: StatIcon
  series?: number[]
}>(), {
  change: '',
  changeLabel: '',
  changeTone: 'positive',
  hint: '',
  tone: 'green',
  icon: 'users',
  series: () => [],
})

const TONES: Record<StatTone, { line: string; rgb: string }> = {
  green: { line: '#22c55e', rgb: '34, 197, 94' },
  teal: { line: '#2dd4bf', rgb: '45, 212, 191' },
  blue: { line: '#3b82f6', rgb: '59, 130, 246' },
  amber: { line: '#f59e0b', rgb: '245, 158, 11' },
}

const sparkOption = computed<EChartsCoreOption>(() => {
  const tone = TONES[props.tone]
  const data = props.series.length ? props.series : [0, 0, 0, 0, 0, 0, 0, 0]
  const max = Math.max(...data, 1)
  return {
    animationDuration: 500,
    grid: { left: 0, right: 0, top: 4, bottom: 0 },
    xAxis: {
      type: 'category',
      boundaryGap: false,
      show: false,
      data: data.map((_, index) => index),
    },
    yAxis: {
      type: 'value',
      show: false,
      min: 0,
      max: max * 1.25,
    },
    series: [
      {
        type: 'line',
        data,
        smooth: 0.42,
        symbol: 'none',
        silent: true,
        lineStyle: { width: 2, color: tone.line },
        areaStyle: {
          color: {
            type: 'linear',
            x: 0,
            y: 0,
            x2: 0,
            y2: 1,
            colorStops: [
              { offset: 0, color: `rgba(${tone.rgb}, 0.30)` },
              { offset: 0.7, color: `rgba(${tone.rgb}, 0.08)` },
              { offset: 1, color: `rgba(${tone.rgb}, 0)` },
            ],
          },
        },
      },
    ],
  }
})

const hintText = computed(() => props.changeLabel || props.hint)
</script>

<template>
  <article class="stat-card" :class="`stat-card--${tone}`">
    <header class="stat-card__head">
      <span class="stat-card__title">{{ title }}</span>
      <span class="stat-card__icon" aria-hidden="true">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
          <template v-if="icon === 'users'">
            <circle cx="9" cy="8" r="3.2"/><path d="M3 20c0-3.3 2.7-6 6-6s6 2.7 6 6"/>
            <path d="M16 5.5a3 3 0 0 1 0 5.6M18 14c2 .9 3 2.6 3 4.5"/>
          </template>
          <template v-else-if="icon === 'user-plus'">
            <circle cx="9" cy="8" r="3.2"/><path d="M3 20c0-3.3 2.7-6 6-6s6 2.7 6 6"/>
            <path d="M18 8v6M15 11h6"/>
          </template>
          <template v-else-if="icon === 'shield'">
            <path d="M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6z"/><path d="m9 12 2 2 4-4"/>
          </template>
          <template v-else>
            <path d="M3 12h4l2.5-6 5 12L17 12h4"/>
          </template>
        </svg>
      </span>
    </header>

    <div class="stat-card__value">{{ value }}</div>

    <div class="stat-card__meta">
      <span
        v-if="change"
        class="stat-card__change"
        :class="`stat-card__change--${changeTone}`"
      >
        <svg
          v-if="changeTone !== 'neutral'"
          viewBox="0 0 16 16"
          fill="none"
          stroke="currentColor"
          stroke-width="1.8"
          stroke-linecap="round"
          stroke-linejoin="round"
          aria-hidden="true"
        >
          <template v-if="changeTone === 'positive'">
            <path d="M2.5 11.5 6.5 7.5l2.5 2.5 4.5-5"/><path d="M10 5h3.5v3.5"/>
          </template>
          <template v-else>
            <path d="M2.5 5.5 6.5 9.5l2.5-2.5 4.5 5"/><path d="M10 11.5h3.5V8"/>
          </template>
        </svg>
        {{ change }}
      </span>
      <span v-if="hintText" class="stat-card__hint">{{ hintText }}</span>
    </div>

    <div class="stat-card__chart">
      <UChart :option="sparkOption" height="44px" :aria-label="`${title}趋势`" />
    </div>
  </article>
</template>

<style scoped>
.stat-card {
  position: relative;
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 158px;
  padding: 18px 18px 0;
  overflow: hidden;
  border: 1px solid var(--border);
  border-radius: 16px;
  background: var(--surface);
  box-shadow: var(--shadow);
  backdrop-filter: blur(14px);
}

.stat-card__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}

.stat-card__title {
  color: var(--text-muted);
  font-size: 12px;
  font-weight: 500;
}

.stat-card__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 34px;
  height: 34px;
  flex: 0 0 34px;
  border-radius: 10px;
  background: rgba(34, 197, 94, 0.14);
  color: #22c55e;
}

.stat-card__icon svg {
  width: 17px;
  height: 17px;
}

.stat-card--teal .stat-card__icon {
  background: rgba(45, 212, 191, 0.14);
  color: #2dd4bf;
}

.stat-card--blue .stat-card__icon {
  background: rgba(59, 130, 246, 0.14);
  color: #3b82f6;
}

.stat-card--amber .stat-card__icon {
  background: rgba(245, 158, 11, 0.14);
  color: #f59e0b;
}

.stat-card__value {
  margin-top: 8px;
  color: var(--text);
  font-size: 26px;
  font-weight: 700;
  line-height: 1.15;
  letter-spacing: -0.02em;
}

.stat-card__meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  margin-top: 8px;
  min-height: 18px;
  font-size: 11px;
}

.stat-card__change {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  font-weight: 600;
}

.stat-card__change svg {
  width: 12px;
  height: 12px;
}

.stat-card__change--positive { color: #22c55e; }
.stat-card__change--negative { color: #ef4444; }
.stat-card__change--neutral { color: var(--text); }

.stat-card__hint {
  color: var(--text-muted);
}

.stat-card__chart {
  margin: auto -18px 0;
  padding-top: 2px;
}
</style>
