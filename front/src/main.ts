import './assets/main.css'

import { createApp } from 'vue'
import { createPinia } from 'pinia'

import App from './App.vue'
import router from './router'
import { useAuthStore } from './stores/auth'

const app = createApp(App)
const pinia = createPinia()

app.use(pinia)

// 凭证走 HttpOnly Cookie，前端不需要向 api 层注入任何 token 访问器。
const auth = useAuthStore(pinia)
void auth.bootstrap()

app.use(router)
app.mount('#app')
