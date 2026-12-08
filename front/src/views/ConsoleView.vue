<script setup lang="ts">
import { computed } from 'vue'
import Card from '@/components/Card.vue'
import ULink from '@/components/u-link.vue'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()

const cards = computed(() => [
  {
    key: 'user',
    label: '当前账户',
    value: auth.user?.display_name ?? '—',
    detail: auth.user?.email ?? '',
    tone: 'accent',
    icon: 'user',
  },
  {
    key: 'passkeys',
    label: '通行密钥',
    value: String(auth.stats.passkeys),
    detail: '已绑定的登录密钥',
    tone: 'success',
    icon: 'key',
  },
  {
    key: 'notes',
    label: '笔记总数',
    value: String(auth.stats.notes),
    detail: '云端记录的笔记',
    tone: 'info',
    icon: 'note',
  },
  {
    key: 'pinned',
    label: '置顶笔记',
    value: String(auth.stats.pinned),
    detail: '已标记为置顶',
    tone: 'warning',
    icon: 'pin',
  },
])

function formatDate(value?: string | null) {
  return value ? new Date(value).toLocaleString() : '—'
}
</script>

<template>
  <div class="console">
    <div class="console__head">
      <div>
        <h1>控制台</h1>
        <p>欢迎回来，{{ auth.user?.display_name }}。这里是你的账户概览。</p>
      </div>
      <div class="console__links">
        <ULink v-if="auth.can('admin:panel')" to="/admin">用户管理 →</ULink>
        <ULink to="/account">管理账户 →</ULink>
      </div>
    </div>

    <div class="console__grid">
      <Card v-for="card in cards" :key="card.key" class="stat">
        <template #head>
          <span class="stat__icon" :class="`stat__icon--${card.tone}`" aria-hidden="true">
            <svg v-if="card.icon === 'user'" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
              <circle cx="12" cy="8" r="4"/>
              <path d="M4 20c0-3.3 3.6-6 8-6s8 2.7 8 6"/>
            </svg>
            <svg v-else-if="card.icon === 'key'" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
              <circle cx="8" cy="8" r="4"/>
              <path d="m11 11 9 9M17 17l2-2M19 19l2-2"/>
            </svg>
            <svg v-else-if="card.icon === 'note'" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
              <path d="M6 3h9l4 4v14H6z"/>
              <path d="M14 3v5h5M9 13h7M9 17h5"/>
            </svg>
            <svg v-else viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
              <path d="M9 3h6l-1 6 4 3v2H6v-2l4-3z"/>
              <path d="m12 14 2 7"/>
            </svg>
          </span>
          <span class="stat__label">{{ card.label }}</span>
        </template>

        <div class="stat__value">{{ card.value }}</div>
        <p class="stat__detail">{{ card.detail }}</p>
      </Card>
    </div>

    <Card title="账户信息" icon="📋" class="console__info">
      <dl class="info">
        <div>
          <dt>用户 ID</dt>
          <dd>{{ auth.user?.id }}</dd>
        </div>
        <div>
          <dt>注册时间</dt>
          <dd>{{ formatDate(auth.user?.created_at) }}</dd>
        </div>
        <div>
          <dt>密码登录</dt>
          <dd>{{ auth.user?.has_password ? '已启用' : '未设置' }}</dd>
        </div>
        <div>
          <dt>登录状态</dt>
          <dd class="online">● 在线</dd>
        </div>
      </dl>
    </Card>
  </div>
</template>

<style scoped>
.console {
  display: flex;
  flex-direction: column;
  gap: 24px;
}

.console__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
}

.console__head h1 {
  font-size: 28px;
}

.console__head p {
  margin-top: 4px;
}

.console__links {
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 6px;
  white-space: nowrap;
}

.console__grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
  gap: 16px;
}

.stat__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 36px;
  height: 36px;
  border-radius: 10px;
  background: var(--accent-10);
  color: var(--accent);
}

.stat__icon svg {
  width: 20px;
  height: 20px;
}

.stat__icon--success { color: #10b981; background: rgba(16, 185, 129, .12); }
.stat__icon--info { color: #0ea5e9; background: rgba(14, 165, 233, .12); }
.stat__icon--warning { color: #f59e0b; background: rgba(245, 158, 11, .12); }

.stat__label {
  color: var(--text);
  font-size: 14px;
  font-weight: 600;
}

.stat__value {
  margin-top: 6px;
  color: var(--text);
  font-size: 30px;
  font-weight: 700;
  line-height: 1.2;
}

.stat__detail {
  font-size: 12px;
}

.info {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
  gap: 12px;
}

.info div {
  padding: 10px 12px;
  border-radius: 10px;
  background: var(--accent-10);
}

.info dt {
  color: var(--text-muted);
  font-size: 12px;
}

.info dd {
  margin-top: 2px;
  color: var(--text);
  font-size: 14px;
  font-weight: 600;
  word-break: break-all;
}

.online {
  color: #10b981;
}
</style>
