<script setup lang="ts">
import Card from '@/components/Card.vue'
import UButton from '@/components/u-button.vue'
import ULink from '@/components/u-link.vue'

const apiBase = (import.meta.env.VITE_API_BASE_URL as string | undefined) ?? 'https://localhost:7036'
const loginAction = `${apiBase.replace(/\/$/, '')}/login`
</script>

<template>
  <div class="auth">
    <Card title="登录 LightStar" icon="🔑">
      <form :action="loginAction" method="post" class="auth__form">
        <div class="field">
          <label for="username">用户名</label>
          <input
            id="username"
            name="username"
            type="text"
            autocomplete="username"
            placeholder="请输入用户名"
            required
            autofocus
          >
        </div>

        <div class="field">
          <label for="password">密码</label>
          <input
            id="password"
            name="password"
            type="password"
            autocomplete="current-password"
            placeholder="请输入密码"
            required
          >
        </div>

        <label class="remember" for="remember-me">
          <input id="remember-me" name="remember-me" type="checkbox">
          <span>记住我</span>
        </label>

        <UButton type="primary" size="large" native-type="submit" block>登录</UButton>
      </form>

      <template #footer>
        <p>还没有账号？<ULink to="/register">立即注册</ULink></p>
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
  width: min(420px, 100%);
}

.auth__form {
  display: flex;
  flex-direction: column;
  gap: 18px;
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

.remember {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  color: var(--text-muted);
  font-size: 14px;
  cursor: pointer;
}

.remember input {
  accent-color: var(--accent);
}

.auth p {
  font-size: 13px;
}
</style>
