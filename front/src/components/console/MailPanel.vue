<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import Card from '@/components/Card.vue'
import UButton from '@/components/UButton.vue'
import { ApiError, api, type MailSettingsUpdate, type MailSettingsView } from '@/api'

const error = ref('')
const notice = ref('')
const loading = ref(false)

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
      // 留空表示不修改：省略字段（undefined）比传空字符串更安全，
      // 后者在服务端会被解释为“清除已保存的密钥”。
      smtp_password: mailForm.smtp_password || undefined,
      api_url: mailForm.api_url.trim() || null,
      api_key: mailForm.api_key || undefined,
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
    notice.value =
      result.delivered === 'dev_logged'
        ? '测试邮件已生成（开发环境：见服务端日志）。'
        : '测试邮件已发送。'
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '测试邮件发送失败'
  } finally {
    testSending.value = false
  }
}

onMounted(() => {
  void loadMail()
})
</script>

<template>
  <Card title="邮件通道" icon="✉️">
    <p class="intro">用于发送邮箱验证码。密钥保存在服务端并加密，保存后不会再次显示。</p>

    <div v-if="error" class="alert" role="alert">{{ error }}</div>
    <div v-if="notice" class="notice" role="status">{{ notice }}</div>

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
      <UButton size="small" :disabled="mailSaving || loading" @click="saveMail">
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

<style scoped>
.alert, .notice {
  padding: 10px 14px;
  border-radius: 10px;
  background: var(--accent-10);
  color: var(--accent);
  font-size: 13px;
  margin: 12px 0;
}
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
</style>
