<script setup lang="ts">
import { computed } from 'vue'
import { createNamespace } from '@/utils/com-factory'

type AvatarSize = 'small' | 'medium' | 'large' | number
type AvatarTone =
  | 'accent'
  | 'green'
  | 'teal'
  | 'blue'
  | 'amber'
  | 'purple'
  | 'pink'
  | 'neutral'

const props = withDefaults(defineProps<{
  name?: string | null
  size?: AvatarSize
  shape?: 'circle' | 'square'
  tone?: AvatarTone
  solid?: boolean
}>(), {
  name: '',
  size: 'medium',
  shape: 'circle',
  tone: 'accent',
  solid: false,
})

const bem = createNamespace('avatar')
const initial = computed(() => (props.name || '?').trim().slice(0, 1).toUpperCase() || '?')
const classes = computed(() => bem(undefined, {
  [props.shape]: true,
  [props.tone]: true,
  solid: props.solid,
  ...(typeof props.size === 'string' ? { [props.size]: true } : {}),
}))
const sizeStyle = computed(() => {
  if (typeof props.size !== 'number') return undefined
  const fontSize = Math.max(10, Math.round(props.size * 0.4))
  return {
    width: `${props.size}px`,
    height: `${props.size}px`,
    fontSize: `${fontSize}px`,
  }
})
</script>

<template>
  <span :class="classes" :style="sizeStyle" aria-hidden="true">
    <slot>{{ initial }}</slot>
  </span>
</template>

<style scoped>
.u-avatar {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: 0 0 auto;
  width: 34px;
  height: 34px;
  border-radius: 50%;
  font-size: 13px;
  font-weight: 700;
  line-height: 1;
  user-select: none;
}

.u-avatar--small {
  width: 32px;
  height: 32px;
  font-size: 12px;
}

.u-avatar--large {
  width: 48px;
  height: 48px;
  font-size: 20px;
}

.u-avatar--square {
  border-radius: 10px;
}

.u-avatar--square.u-avatar--large {
  border-radius: 14px;
}

.u-avatar--accent { background: var(--accent-10); color: var(--accent); }
.u-avatar--green { background: rgba(34, 197, 94, 0.14); color: #22c55e; }
.u-avatar--teal { background: rgba(45, 212, 191, 0.14); color: #2dd4bf; }
.u-avatar--blue { background: rgba(59, 130, 246, 0.14); color: #3b82f6; }
.u-avatar--amber { background: var(--warning-10); color: var(--warning); }
.u-avatar--purple { background: rgba(168, 85, 247, 0.14); color: #a855f7; }
.u-avatar--pink { background: rgba(236, 72, 153, 0.14); color: #ec4899; }
.u-avatar--neutral { background: var(--muted-10); color: var(--text-muted); }

.u-avatar--solid { color: #fff; }
.u-avatar--solid.u-avatar--accent { background: var(--accent); }
.u-avatar--solid.u-avatar--green { background: #22c55e; }
.u-avatar--solid.u-avatar--teal { background: #14b8a6; }
.u-avatar--solid.u-avatar--blue { background: #309ef2; }
.u-avatar--solid.u-avatar--amber { background: #f59e0b; }
.u-avatar--solid.u-avatar--purple { background: #a855f7; }
.u-avatar--solid.u-avatar--pink { background: #ec4899; }
.u-avatar--solid.u-avatar--neutral { background: var(--text-muted); }
</style>
