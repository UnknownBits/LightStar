<script setup lang="ts">
import { computed } from 'vue'
import { createNamespace } from '@/utils/com-factory'

const props = withDefaults(defineProps<{
  percent?: number
  color?: string
  height?: string
  ariaLabel?: string
  steps?: number
}>(), {
  percent: 0,
  color: '',
  height: '6px',
  ariaLabel: '进度',
  steps: 1,
})

const bem = createNamespace('progress')
const stepsCount = computed(() => Math.max(1, Math.floor(props.steps)))
const clamped = computed(() => Math.min(100, Math.max(0, props.percent)))
const classes = computed(() => bem(undefined, { steps: stepsCount.value > 1 }))
const fillStyle = computed(() => ({
  width: `${clamped.value}%`,
  ...(props.color ? { background: props.color } : {}),
}))

function segmentActive(index: number): boolean {
  return clamped.value + 0.0001 >= (index / stepsCount.value) * 100
}
</script>

<template>
  <div
    :class="classes"
    role="progressbar"
    :aria-label="ariaLabel"
    aria-valuemin="0"
    aria-valuemax="100"
    :aria-valuenow="clamped"
    :style="{ height }"
  >
    <div v-if="stepsCount > 1" :class="bem('steps')">
      <span
        v-for="index in stepsCount"
        :key="index"
        :class="bem('segment', { active: segmentActive(index) })"
        :style="segmentActive(index) && color ? { background: color } : undefined"
      />
    </div>
    <div v-else :class="bem('fill')" :style="fillStyle" />
  </div>
</template>

<style scoped>
.u-progress {
  width: 100%;
  overflow: hidden;
  border-radius: 999px;
  background: var(--muted-10);
}

.u-progress__fill {
  height: 100%;
  border-radius: 999px;
  background: var(--accent);
  transition: width 0.4s ease;
}

.u-progress--steps {
  overflow: visible;
  background: transparent;
}

.u-progress__steps {
  display: flex;
  gap: 4px;
  width: 100%;
  height: 100%;
}

.u-progress__segment {
  flex: 1;
  border-radius: 999px;
  background: var(--border);
  transition: background-color 0.2s ease;
}

.u-progress__segment--active {
  background: var(--accent);
}
</style>
