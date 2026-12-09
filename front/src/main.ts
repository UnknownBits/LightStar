import './assets/main.css'

import { createApp } from 'vue'
import { createPinia } from 'pinia'

import App from './App.vue'
import router from './router'
import { api, setRefreshHandler, setTokenProvider, setTokenSetter } from './api'
import { useAuthStore } from './stores/auth'

const app = createApp(App)
const pinia = createPinia()

app.use(pinia)

const auth = useAuthStore(pinia)
setTokenProvider(() => auth.token)
setTokenSetter((token) => auth.applyToken(token))
setRefreshHandler(async () => {
  const session = await api.refresh()
  auth.applySession(session)
  return session.token
})
void auth.bootstrap()

app.use(router)
app.mount('#app')
