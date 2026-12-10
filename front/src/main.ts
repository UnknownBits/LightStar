import './assets/main.css'

import { createApp } from 'vue'
import { createPinia } from 'pinia'

import App from './App.vue'
import router from './router'
import { setUnauthorizedHandler } from './api'
import { useAuthStore } from './stores/auth'

const app = createApp(App)
const pinia = createPinia()

app.use(pinia)
app.use(router)

const auth = useAuthStore(pinia)

// BFF：令牌只存在于 HttpOnly Cookie，清理旧版本遗留的本地令牌。
localStorage.removeItem('lightstar.token')

let redirecting = false
setUnauthorizedHandler(() => {
  auth.clear()
  const current = router.currentRoute.value
  if (!current.meta.requiresAuth || redirecting) return
  redirecting = true
  void router
    .replace({ name: 'login', query: { redirect: current.fullPath } })
    .finally(() => {
      redirecting = false
    })
})

void auth.bootstrap()

app.mount('#app')
