<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import Card from '@/components/Card.vue'
import UButton from '@/components/u-button.vue'
import ULink from '@/components/u-link.vue'
import { ApiError, api, type MailSettingsUpdate, type MailSettingsView, type PublicUser } from '@/api'
import { useAuthStore } from '@/stores/auth'
import { accountStatusLabel } from '@/utils/account-status'

const auth = useAuthStore()
type ViewKey = 'overview' | 'users' | 'mail'

/** 用户列表行：邮箱仅在有 user:email:read 权限时才返回。 */
type UserListRow = PublicUser & { last_login_at?: string | null }

const users = ref<Array<Omit<UserListRow, 'email'> & { email?: string }>>([])
const activeView = ref<ViewKey>('overview')
const sidebarCollapsed = ref(false)
const error = ref('')
const notice = ref('')
const loading = ref(false)

const navGroups = [
  {
    title: '工作台',
    items: [{ key: 'overview' as ViewKey, label: '概览', icon: 'grid' }],
  },
  {
    title: '账户体系',
    items: [
      { key: 'users' as ViewKey, label: '用户列表', icon: 'users' },
      { key: 'mail' as ViewKey, label: '邮件设置', icon: 'mail' },
    ],
  },
]

const VIEW_META: Record<ViewKey, { title: string; subtitle: string }> = {
  overview: { title: '概览', subtitle: '账户体系的关键指标与近期动态。' },
  users: { title: '用户列表', subtitle: '查看已注册的账户及其状态。' },
  mail: { title: '邮件设置', subtitle: '配置邮箱验证使用的发送通道。密钥不会显示。' },
}

const viewMeta = computed(() => VIEW_META[activeView.value])
const userCount = computed(() => users.value.length)
const unverifiedCount = computed(
  () => users.value.filter((u) => u.status === 'unverified').length,
)
const recentUsers = computed(() => users.value.slice(0, 6))

const mail = ref<MailSettingsView | null>(null)
const mailForm = reactive({
  provider: 'smtp' as 'smtp' | 'api',
  enabled: false,
  from_name: '',
  from_email: '',
  smtp_host: '',
  smtp_port: 587 as number | null,
  smtp_tls: 'starttls' as 'starttls' | 'implicit' | 'none',
  smtp_username: '',
  smtp_password: '',
  api_url: '',
  api_key: '',
  api_body_template: '',
})
const mailSaving = ref(false)
const testTo = ref('')
const testSending = ref(false)

function applyMailForm(data: MailSettingsView) {
  mail.value = data
  mailForm.provider = data.provider
  mailForm.enabled = data.enabled
  mailForm.from_name = data.from_name
  mailForm.from_email = data.from_email
  mailForm.smtp_host = data.smtp_host ?? ''
  mailForm.smtp_port = data.smtp_port ?? 587
  mailForm.smtp_tls = data.smtp_tls
  mailForm.smtp_username = data.smtp_username ?? ''
  mailForm.smtp_password = ''
  mailForm.api_url = data.api_url ?? ''
  mailForm.api_key = ''
  mailForm.api_body_template = data.api_body_template ?? ''
}

async function loadMail() {
  error.value = ''
  loading.value = true
  try {
    applyMailForm(await api.mailSettings())
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '加载邮件设置失败'
  } finally {
    loading.value = false
  }
}

async function saveMail() {
  error.value = ''
  notice.value = ''
  mailSaving.value = true
  try {
    const payload: Partial<MailSettingsUpdate> = {
      provider: mailForm.provider,
      enabled: mailForm.enabled,
      from_name: mailForm.from_name.trim(),
      from_email: mailForm.from_email.trim(),
      smtp_host: mailForm.smtp_host.trim() || null,
      smtp_port: mailForm.smtp_port,
      smtp_tls: mailForm.smtp_tls,
      smtp_username: mailForm.smtp_username.trim() || null,
      smtp_password: mailForm.smtp_password,
      api_url: mailForm.api_url.trim() || null,
      api_key: mailForm.api_key,
      api_body_template: mailForm.api_body_template.trim() || null,
    }
    applyMailForm(await api.updateMailSettings(payload))
    notice.value = '邮件设置已保存（密钥留空表示保持不变）。'
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '保存邮件设置失败'
  } finally {
    mailSaving.value = false
  }
}

async function sendTest() {
  error.value = ''
  notice.value = ''
  if (!testTo.value.trim()) {
    error.value = '请填写测试收件邮箱'
    return
  }
  testSending.value = true
  try {
    const result = await api.sendTestMail(testTo.value.trim())
    notice.value = result.delivered === 'dev_logged' ? '测试邮件已生成（开发环境：见服务端日志）。' : '测试邮件已发送。'
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '测试邮件发送失败'
  } finally {
    testSending.value = false
  }
}

const overviewCards = computed(() => [
  { label: '总用户数', value: users.value.length, tone: 'accent', icon: 'users' },
  { label: '近 7 天注册', value: users.value.filter((u) => isRecent(u.created_at)).length, tone: 'success', icon: 'star' },
  { label: '通行密钥账户', value: users.value.filter((u) => u.passkey_count > 0).length, tone: 'warning', icon: 'shield' },
])

function formatDate(value?: string | null) {
  return value ? new Date(value).toLocaleString() : '—'
}

function isRecent(value?: string | null) {
  if (!value) return false
  return Date.now() - new Date(value).getTime() < 7 * 24 * 60 * 60 * 1000
}

async function load() {
  error.value = ''
  loading.value = true
  try {
    users.value = (await api.listUsers()).users
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '加载失败'
  } finally {
    loading.value = false
  }
}

onMounted(() => {
  if (!auth.isAuthenticated) return
  void load()
  void loadMail()
})
</script>

<template>
  <div class="console-root">
    <div class="console-shell" :class="{ 'is-collapsed': sidebarCollapsed }">
      <aside class="sidebar">
        <nav class="sidebar__nav">
          <div v-for="group in navGroups" :key="group.title" class="sidebar__group">
            <div v-if="!sidebarCollapsed" class="sidebar__group-title">{{ group.title }}</div>
            <button
              v-for="item in group.items"
              :key="item.key"
              class="sidebar__item"
              :class="{ active: activeView === item.key }"
              :title="item.label"
              @click="activeView = item.key"
            >
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true">
                <template v-if="item.icon === 'grid'">
                  <rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/>
                  <rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/>
                </template>
                <template v-else-if="item.icon === 'mail'">
                  <rect x="3" y="5" width="18" height="14" rx="2"/><path d="m3 7 9 6 9-6"/>
                </template>
                <template v-else>
                  <circle cx="9" cy="8" r="3.2"/><path d="M3 20c0-3.3 2.7-6 6-6s6 2.7 6 6"/>
                  <path d="M16 5.5a3 3 0 0 1 0 5.6M18 14c2 .9 3 2.6 3 4.5"/>
                </template>
              </svg>
              <span v-if="!sidebarCollapsed" class="sidebar__label">{{ item.label }}</span>
            </button>
          </div>
        </nav>

        <div class="sidebar__footer">
          <template v-if="!sidebarCollapsed">
            <div class="sidebar__profile">
              <span class="sidebar__avatar">{{ (auth.user?.display_name ?? 'A').slice(0, 1).toUpperCase() }}</span>
              <div>
                <strong>{{ auth.user?.display_name }}</strong>
                <small>账户</small>
              </div>
            </div>
            <ULink to="/account">我的账户</ULink>
            <ULink to="/">返回首页</ULink>
          </template>
          <span v-else class="sidebar__avatar" title="我的账户">A</span>
        </div>
      </aside>

      <main class="console-main">
        <div class="console__head">
          <div>
            <h1>{{ viewMeta.title }}</h1>
            <p>{{ viewMeta.subtitle }}</p>
          </div>
          <div class="console__actions">
            <UButton size="small" outline @click="sidebarCollapsed = !sidebarCollapsed">
              {{ sidebarCollapsed ? '展开侧栏' : '收起侧栏' }}
            </UButton>
            <ULink to="/account">我的账户 →</ULink>
          </div>
        </div>

        <div v-if="error" class="alert" role="alert">{{ error }}</div>
        <div v-if="notice" class="notice" role="status">{{ notice }}</div>

        <template v-if="activeView === 'overview'">
          <div class="stats-grid">
            <Card v-for="card in overviewCards" :key="card.label" class="stat">
              <template #head>
                <span class="stat__icon" :class="`stat__icon--${card.tone}`" aria-hidden="true">
                  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
                    <template v-if="card.icon === 'users'">
                      <circle cx="9" cy="8" r="3.2"/><path d="M3 20c0-3.3 2.7-6 6-6s6 2.7 6 6"/>
                    </template>
                    <template v-else-if="card.icon === 'star'">
                      <path d="m12 3 2.7 5.6 6.1.9-4.4 4.3 1 6.1-5.4-2.9-5.4 2.9 1-6.1L3.2 9.5l6.1-.9z"/>
                    </template>
                    <template v-else>
                      <path d="M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6z"/>
                    </template>
                  </svg>
                </span>
                <span class="stat__label">{{ card.label }}</span>
              </template>
              <div class="stat__value">{{ card.value }}</div>
            </Card>
          </div>

          <div class="overview-grid">
            <Card title="近期用户" icon="🕘">
              <div class="recent-head">
                <span>用户</span>
                <span>注册时间</span>
              </div>
              <ul class="recent">
                <li v-for="row in recentUsers" :key="row.id">
                  <div class="recent-user">
                    <ULink :to="`/user/${row.id}`">{{ row.display_name }}</ULink>
                    <small :title="row.email">{{ row.email ?? '—' }}</small>
                  </div>
                  <span class="recent-date">{{ formatDate(row.created_at) }}</span>
                </li>
              </ul>
              <p v-if="!recentUsers.length" class="intro">暂无用户数据。</p>
            </Card>

            <Card title="快捷操作" icon="⚡">
              <div class="quick">
                <UButton size="small" @click="activeView = 'users'">查看用户列表</UButton>
                <UButton size="small" outline @click="load" :disabled="loading">刷新数据</UButton>
              </div>
            </Card>
          </div>
        </template>

        <template v-else-if="activeView === 'users'">
          <Card title="用户列表" icon="👥" class="user-card">
            <div class="toolbar">
              <p>
                共 {{ userCount }} 位用户
                <span v-if="unverifiedCount"> · {{ unverifiedCount }} 位未验证</span>
              </p>
              <UButton size="small" outline :disabled="loading" @click="load">刷新</UButton>
            </div>
            <div class="table-scroll">
              <table>
                <thead>
                  <tr>
                    <th>用户</th>
                    <th>邮箱</th>
                    <th>状态</th>
                    <th>注册时间</th>
                    <th>最近登录</th>
                  </tr>
                </thead>
                <tbody>
                  <tr v-for="row in users" :key="row.id">
                    <td class="cell-name"><ULink :to="`/user/${row.id}`">{{ row.display_name }}</ULink></td>
                    <td class="cell-email" :title="row.email">{{ row.email ?? '—' }}</td>
                    <td>
                      <span class="status-badge" :class="`status-badge--${row.status}`">
                        {{ accountStatusLabel(row.status) }}
                      </span>
                    </td>
                    <td class="cell-date">{{ formatDate(row.created_at) }}</td>
                    <td class="cell-date">{{ formatDate(row.last_login_at) }}</td>
                  </tr>
                </tbody>
              </table>
            </div>
          </Card>
        </template>

        <template v-else-if="activeView === 'mail'">
          <Card title="邮件通道" icon="✉️">
            <p class="intro">用于发送邮箱验证码。密钥保存在服务端并加密，保存后不会再次显示。</p>
            <div class="mail-grid">
              <div class="field">
                <label>启用邮件服务</label>
                <label class="switch-line">
                  <input v-model="mailForm.enabled" type="checkbox">
                  <span>{{ mailForm.enabled ? '已启用' : '未启用' }}</span>
                </label>
              </div>
              <div class="field">
                <label>通道类型</label>
                <select v-model="mailForm.provider">
                  <option value="smtp">SMTP</option>
                  <option value="api">邮件服务商 API</option>
                </select>
              </div>
              <div class="field">
                <label>发件人名称</label>
                <input v-model="mailForm.from_name" type="text" placeholder="LightStar">
              </div>
              <div class="field">
                <label>发件邮箱</label>
                <input v-model="mailForm.from_email" type="email" placeholder="no-reply@example.com">
              </div>
            </div>

            <template v-if="mailForm.provider === 'smtp'">
              <h3 class="mail-subtitle">SMTP 配置</h3>
              <div class="mail-grid">
                <div class="field"><label>SMTP 主机</label><input v-model="mailForm.smtp_host" type="text" placeholder="smtp.example.com"></div>
                <div class="field"><label>端口</label><input v-model.number="mailForm.smtp_port" type="number" min="1" max="65535"></div>
                <div class="field">
                  <label>加密方式</label>
                  <select v-model="mailForm.smtp_tls">
                    <option value="starttls">STARTTLS（587）</option>
                    <option value="implicit">Implicit TLS（465）</option>
                    <option value="none">不加密（本地调试）</option>
                  </select>
                </div>
                <div class="field"><label>用户名</label><input v-model="mailForm.smtp_username" type="text"></div>
                <div class="field">
                  <label>密码 {{ mail?.smtp_password_set ? '（已保存，留空则不修改）' : '' }}</label>
                  <input v-model="mailForm.smtp_password" type="password" autocomplete="new-password">
                </div>
              </div>
            </template>

            <template v-else>
              <h3 class="mail-subtitle">邮件服务商 API 配置</h3>
              <div class="mail-grid">
                <div class="field"><label>API 地址</label><input v-model="mailForm.api_url" type="url" placeholder="https://api.resend.com/emails"></div>
                <div class="field">
                  <label>API Key {{ mail?.api_key_set ? '（已保存，留空则不修改）' : '' }}</label>
                  <input v-model="mailForm.api_key" type="password" autocomplete="new-password">
                </div>
                <div class="field field--wide">
                  <label>请求体模板（JSON）</label>
                  <textarea v-model="mailForm.api_body_template" rows="5" placeholder='{"from":"{{from_name}} <{{from}}>","to":["{{to}}"],"subject":"{{subject}}","text":"{{body}}"}'></textarea>
                  <small>可用变量：from_name、from、to、subject、body（用双花括号包裹）。留空使用 Resend 风格默认模板。</small>
                </div>
              </div>
            </template>

            <div class="panel__actions">
              <UButton size="small" :disabled="mailSaving" @click="saveMail">
                {{ mailSaving ? '保存中…' : '保存设置' }}
              </UButton>
            </div>

            <h3 class="mail-subtitle">发送测试邮件</h3>
            <div class="verify-box">
              <input v-model="testTo" type="email" placeholder="测试收件邮箱">
              <UButton size="small" outline :disabled="testSending || !testTo.trim()" @click="sendTest">
                {{ testSending ? '发送中…' : '发送测试邮件' }}
              </UButton>
            </div>
          </Card>
        </template>
      </main>
    </div>
  </div>
</template>

<style scoped>
.console-root { width: 100%; }
.console-shell { display: flex; align-items: stretch; }

.sidebar {
  position: sticky;
  top: 64px;
  flex: 0 0 240px;
  width: 240px;
  height: calc(100vh - 64px);
  display: flex;
  flex-direction: column;
  padding: 16px 12px;
  border-right: 1px solid var(--border);
  background: var(--sidebar-bg, var(--surface));
  overflow-y: auto;
  transition: width 0.2s ease, flex-basis 0.2s ease;
}
.console-shell.is-collapsed .sidebar { flex-basis: 72px; width: 72px; }

.sidebar__nav { flex: 1; display: flex; flex-direction: column; gap: 18px; padding-top: 16px; }
.sidebar__group-title {
  padding: 0 10px 6px;
  color: var(--text-muted);
  font-size: 11px;
  font-weight: 600;
  letter-spacing: 0.5px;
}
.sidebar__item {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  padding: 9px 10px;
  border: 0;
  border-radius: 10px;
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: 13px;
  cursor: pointer;
  transition: background-color 0.2s ease, color 0.2s ease;
}
.sidebar__item svg { width: 18px; height: 18px; flex: 0 0 18px; }
.sidebar__item:hover { background: var(--accent-10); color: var(--accent); }
.sidebar__item.active { background: var(--accent-10); color: var(--accent); font-weight: 600; }
.sidebar__label { white-space: nowrap; }

.sidebar__footer {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding-top: 14px;
  border-top: 1px solid var(--border);
  font-size: 12px;
}
.sidebar__footer small { color: var(--text-muted); font-size: 11px; }
.console-shell.is-collapsed .sidebar__footer { align-items: center; }
.sidebar__profile {
  display: flex;
  align-items: center;
  gap: 10px;
  padding-bottom: 10px;
  margin-bottom: 4px;
  border-bottom: 1px solid var(--border);
}
.sidebar__avatar {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 34px;
  height: 34px;
  flex: 0 0 34px;
  border-radius: 50%;
  background: #10b981;
  color: #fff;
  font-size: 13px;
  font-weight: 700;
}
.sidebar__profile strong { display: block; color: var(--text); font-size: 13px; }
.sidebar__profile small { display: block; color: var(--text-muted); font-size: 11px; }

.console-main { flex: 1; min-width: 0; padding: 24px 28px 40px; }
.console__head { display: flex; align-items: center; justify-content: space-between; gap: 16px; margin-bottom: 18px; }
.console__head h1 { font-size: 26px; }
.console__head p { margin-top: 4px; }
.console__actions { display: flex; align-items: center; gap: 12px; white-space: nowrap; }

.alert, .notice {
  padding: 10px 14px;
  border-radius: 10px;
  background: var(--accent-10);
  color: var(--accent);
  font-size: 13px;
  margin-bottom: 12px;
}

.stats-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); gap: 14px; }
.stat__icon {
  display: inline-flex; align-items: center; justify-content: center;
  width: 34px; height: 34px; border-radius: 10px;
  background: var(--accent-10); color: var(--accent);
}
.stat__icon svg { width: 18px; height: 18px; }
.stat__icon--success { color: #10b981; background: rgba(16, 185, 129, .12); }
.stat__icon--warning { color: #f59e0b; background: rgba(245, 158, 11, .12); }
.stat__label { color: var(--text); font-size: 13px; font-weight: 600; }
.stat__value { margin-top: 6px; color: var(--text); font-size: 28px; font-weight: 700; line-height: 1.2; }

.overview-grid { display: grid; grid-template-columns: minmax(0, 1.4fr) minmax(240px, 1fr); gap: 14px; margin-top: 16px; }
.recent-head, .recent li {
  display: grid;
  grid-template-columns: minmax(0, 1.6fr) minmax(140px, 1fr);
  align-items: center;
  gap: 12px;
  padding: 8px 0;
  border-bottom: 1px solid var(--border);
}
.recent-head { color: var(--text-muted); font-size: 11px; font-weight: 600; padding-top: 0; }
.recent { display: flex; flex-direction: column; list-style: none; }
.recent li:last-child { border-bottom: 0; }
.recent-user { min-width: 0; }
.recent strong { display: block; color: var(--text); font-size: 13px; }
.recent small { display: block; color: var(--text-muted); font-size: 11px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.recent-date { color: var(--text-muted); font-size: 12px; white-space: nowrap; }
.quick { display: flex; flex-direction: column; gap: 8px; }

.user-card { width: 100%; }
.toolbar { display: flex; align-items: center; justify-content: space-between; margin-bottom: 12px; }
.table-scroll { overflow-x: auto; }
table { width: 100%; min-width: 560px; border-collapse: collapse; font-size: 13px; }
th, td { padding: 8px 10px; border-bottom: 1px solid var(--border); text-align: left; color: var(--text); }
th { color: var(--text-muted); font-size: 12px; font-weight: 600; }
.cell-name { white-space: nowrap; }
.cell-email { max-width: 260px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.cell-date { white-space: nowrap; }
.intro { font-size: 13px; }
.mail-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 14px; margin: 16px 0; }
.field { display: flex; flex-direction: column; gap: 6px; }
.field--wide { grid-column: 1 / -1; }
.field label { color: var(--text-muted); font-size: 12px; font-weight: 600; }
.field input:not([type="checkbox"]), .field select, .field textarea {
  width: 100%; padding: 9px 11px; border-radius: 8px;
  border: 1px solid var(--border); background: var(--surface-strong);
  color: var(--text); font: inherit; outline: 0;
}
.field small { color: var(--text-muted); font-size: 11px; }
.switch-line {
  display: flex; flex-direction: row; align-items: center; gap: 8px;
  width: auto; padding: 6px 0;
  color: var(--text); font-size: 13px; cursor: pointer;
}
.switch-line input[type="checkbox"] {
  width: 16px; height: 16px; flex: 0 0 16px; margin: 0; padding: 0;
  accent-color: var(--accent); cursor: pointer;
}
.mail-subtitle { margin: 18px 0 4px; font-size: 14px; }
.verify-box { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; margin-top: 8px; }
.verify-box input { flex: 1; min-width: 180px; padding: 8px 10px; border-radius: 8px; border: 1px solid var(--border); background: var(--surface-strong); color: var(--text); font: inherit; outline: 0; }
.panel__actions { margin-top: 14px; }

.status-badge {
  display: inline-block;
  padding: 2px 9px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 600;
  white-space: nowrap;
}
.status-badge--active { background: rgba(16, 185, 129, .12); color: #10b981; }
.status-badge--unverified { background: rgba(245, 158, 11, .14); color: #f59e0b; }
.status-badge--disabled { background: rgba(239, 68, 68, .12); color: #ef4444; }

@media (max-width: 900px) {
  .overview-grid { grid-template-columns: 1fr; }
}
@media (max-width: 760px) {
  .sidebar { flex-basis: 64px; width: 64px; }
  .sidebar__group-title, .sidebar__label, .sidebar__footer { display: none; }
  .sidebar__item { justify-content: center; }
  .console__actions .u-link { display: none; }
  .recent-head, .recent li { grid-template-columns: minmax(0, 1fr); }
  .recent-date { display: none; }
}
</style>
