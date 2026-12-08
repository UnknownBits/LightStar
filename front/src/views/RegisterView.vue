<script setup lang="ts">
import { ref } from 'vue'
import Card from '@/components/Card.vue'
import UButton from '@/components/u-button.vue'
import ULink from '@/components/u-link.vue'

const notice = ref('')

function submit() {
  notice.value = '注册接口正在接入中，敬请期待。'
}
</script>

<template>
  <div class="auth">
    <Card title="注册 LightStar 账号" icon="✨">
      <form class="auth__form" @submit.prevent="submit">
        <div class="field">
          <label for="reg-username">用户名</label>
          <input
            id="reg-username"
            name="username"
            type="text"
            autocomplete="username"
            placeholder="请输入用户名"
            required
          >
        </div>

        <div class="field">
          <label for="reg-email">邮箱</label>
          <input
            id="reg-email"
            name="email"
            type="email"
            autocomplete="email"
            placeholder="请输入邮箱"
            required
          >
        </div>

        <div class="field">
          <label for="reg-password">密码</label>
          <input
            id="reg-password"
            name="password"
            type="password"
            autocomplete="new-password"
            placeholder="请输入密码"
            required
          >
        </div>

        <div class="field">
          <label for="reg-confirm">确认密码</label>
          <input
            id="reg-confirm"
            name="confirm"
            type="password"
            autocomplete="new-password"
            placeholder="请再次输入密码"
            required
          >
        </div>

        <UButton type="success" size="large" native-type="submit" block>创建账号</UButton>
      </form>

      <p v-if="notice" class="notice" role="status">{{ notice }}</p>

      <template #footer>
        <p>已有账号？<ULink to="/login">返回登录</ULink></p>
      </template>
    </Card>
  </div>
</template>

<style scoped>
.auth {
  display: flex;
  justify-content: center;
  padding: 24px 0;
}

.auth :deep(.u-card) {
  width: min(460px, 100%);
}

.auth__form {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.field label {
  color: var(--text);
  font-size: 14px;
  font-weight: 600;
}

.field input {
  width: 100%;
  padding: 11px 14px;
  border: 1px solid var(--border);
  border-radius: 10px;
  outline: 0;
  background: var(--surface-strong);
  color: var(--text);
  font: inherit;
  transition: border-color 0.2s ease, box-shadow 0.2s ease;
}

.field input:focus {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-10);
}

.notice {
  padding: 10px 14px;
  border-radius: 10px;
  background: var(--accent-10);
  color: var(--accent);
  font-size: 13px;
}

.auth p {
  font-size: 13px;
}
</style>
