import { createRouter, createWebHistory, type RouteRecordRaw } from 'vue-router'
import HomeView from '@/views/HomeView.vue'
import { useAuthStore } from '@/stores/auth'

const routes: RouteRecordRaw[] = [
  {
    path: '/',
    name: 'home',
    component: HomeView,
    meta: { title: '首页' },
  },
  {
    path: '/auth/login',
    name: 'login',
    component: () => import('@/views/LoginView.vue'),
    meta: { title: '登录' },
  },
  {
    path: '/register',
    name: 'register',
    component: () => import('@/views/RegisterView.vue'),
    meta: { title: '注册' },
  },
  {
    path: '/account',
    name: 'account',
    component: () => import('@/views/AccountView.vue'),
    meta: { title: '账户', requiresAuth: true },
  },
  {
    path: '/user',
    name: 'user-home',
    component: () => import('@/views/UserView.vue'),
    meta: { title: '用户主页', requiresAuth: true },
  },
  {
    path: '/user/:uid',
    name: 'user-profile',
    component: () => import('@/views/UserView.vue'),
    meta: { title: '用户主页', requiresAuth: true },
  },
  {
    path: '/friends',
    name: 'friends',
    component: () => import('@/views/FriendsView.vue'),
    meta: { title: '好友与关注', requiresAuth: true, permission: 'friend:manage' },
  },
  {
    path: '/posts',
    name: 'posts',
    component: () => import('@/views/PostsView.vue'),
    meta: { title: '社区帖子' },
  },
  {
    path: '/posts/mine',
    name: 'my-posts',
    component: () => import('@/views/MyPostsView.vue'),
    meta: { title: '我的帖子', requiresAuth: true },
  },
  {
    path: '/posts/new',
    name: 'post-new',
    component: () => import('@/views/PostEditorView.vue'),
    meta: { title: '发布帖子', requiresAuth: true, permission: 'post:create' },
  },
  {
    path: '/posts/:id/edit',
    name: 'post-edit',
    component: () => import('@/views/PostEditorView.vue'),
    meta: { title: '编辑帖子', requiresAuth: true, permission: 'post:create' },
  },
  {
    path: '/posts/:id',
    name: 'post-detail',
    component: () => import('@/views/PostDetailView.vue'),
    meta: { title: '帖子详情' },
  },
  {
    path: '/console',
    name: 'console',
    component: () => import('@/views/ConsoleView.vue'),
    meta: {
      title: '管理控制台',
      requiresAuth: true,
      requiresManager: true,
      layout: 'console',
    },
  },
  {
    path: '/admin',
    redirect: { name: 'console' },
  },
]

// 组件示例页仅在 Vite 开发模式（debug）下注册；
// 生产构建会替换为 false，整个路由与示例页面 chunk 会被移除。
if (import.meta.env.DEV) {
  routes.push({
    path: '/example',
    name: 'example',
    component: () => import('@/views/ExampleView.vue'),
    meta: { title: '组件示例' },
  })
}

routes.push({
  path: '/:pathMatch(.*)*',
  name: 'not-found',
  component: () => import('@/views/NotFoundView.vue'),
  meta: { title: '页面不存在' },
})

const router = createRouter({
  history: createWebHistory(import.meta.env.BASE_URL),
  routes,
})

router.beforeEach(async (to) => {
  if (!to.meta.requiresAuth) return true
  const auth = useAuthStore()
  // 始终等待会话恢复完成（并发共享同一 Promise），避免误跳登录页。
  await auth.bootstrap()
  if (!auth.isAuthenticated) {
    return { name: 'login', query: { redirect: to.fullPath } }
  }
  // 前端只是 UX 层：真正的权限判定在服务端，这里挡掉无权访问的页面入口。
  if (to.meta.requiresManager && !auth.canManage) {
    return { name: 'account' }
  }
  if (typeof to.meta.permission === 'string' && !auth.can(to.meta.permission)) {
    return { name: 'posts' }
  }
  return true
})

router.afterEach((to) => {
  const title = String(to.meta.title ?? '')
  document.title = title ? `${title} | LightStar 社区` : 'LightStar 社区'
})

export default router
