<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import Card from '@/components/Card.vue'
import UButton from '@/components/UButton.vue'
import ULink from '@/components/ULink.vue'
import PostCard from '@/components/posts/PostCard.vue'
import { ApiError, api, type PostSummary } from '@/api'

const router = useRouter()

const latestPosts = ref<PostSummary[]>([])
const latestLoading = ref(true)
const latestError = ref('')

async function loadLatest() {
  latestLoading.value = true
  latestError.value = ''
  try {
    latestPosts.value = (await api.listPosts({ limit: 5 })).posts
  } catch (err) {
    latestError.value = err instanceof ApiError ? err.message : '加载最新帖子失败'
  } finally {
    latestLoading.value = false
  }
}

onMounted(() => {
  void loadLatest()
})

const features = [
  {
    icon: '🛡️',
    title: '服务器状态',
    description: '随时掌握 LightStar Server 的在线状态、版本信息与延迟表现。',
  },
  {
    icon: '📢',
    title: '社区动态',
    description: '第一时间获取开服公告、活动预告与版本更新说明。',
  },
  {
    icon: '🎮',
    title: '玩家指南',
    description: '快速上手服务器规则、常用指令与玩法介绍。',
  },
]
</script>

<template>
  <div class="home">
    <section class="hero">
      <div class="hero__content">
        <span class="hero__badge">Minecraft 社区服务器</span>
        <h1>欢迎来到 LightStar</h1>
        <p>与志同道合的玩家一起探索、建造与冒险。加入我们，开启属于你的方块世界。</p>
        <div class="hero__actions">
          <UButton type="primary" size="large" @click="router.push('/register')">立即加入</UButton>
          <UButton outline size="large" @click="router.push('/auth/login')">登录社区</UButton>
        </div>
      </div>
      <div class="hero__panel" aria-hidden="true">
        <div class="hero__orb" />
        <p>LIGHTSTAR SERVER</p>
        <span>在线 · 一个可持续冒险的世界</span>
      </div>
    </section>

    <section class="features">
      <h2>社区功能</h2>
      <div class="features__grid">
        <Card
          v-for="feature in features"
          :key="feature.title"
          :title="feature.title"
          :icon="feature.icon"
        >
          {{ feature.description }}
        </Card>
      </div>
    </section>

    <section class="latest-posts">
      <div class="latest-posts__backdrop" aria-hidden="true" />
      <Card class="latest-posts__card">
        <template #head>
          <div class="latest-head">
            <div class="latest-head__title">
              <span class="latest-head__icon" aria-hidden="true">📝</span>
              <h3>最新帖子</h3>
            </div>
            <ULink to="/posts">查看全部帖子 →</ULink>
          </div>
        </template>

        <div class="latest-body">
          <p class="latest-sub">看看社区最近在讨论什么，游客也能直接阅读。</p>

          <div v-if="latestError" class="latest-error" role="alert">
            <span>{{ latestError }}</span>
            <UButton size="small" outline @click="loadLatest">重试</UButton>
          </div>
          <div v-else-if="latestLoading" class="latest-loading">正在加载最新帖子…</div>
          <div v-else-if="latestPosts.length" class="latest-list">
            <PostCard v-for="post in latestPosts" :key="post.id" :post="post" />
          </div>
          <div v-else class="latest-empty">
            <p>还没有公开帖子，登录后发布第一篇吧。</p>
            <ULink to="/posts/new">去发帖 →</ULink>
          </div>
        </div>
      </Card>
    </section>

    <section class="start">
      <Card title="快速开始">
        <ol class="start__steps">
          <li>注册一个 LightStar 社区账号</li>
          <li>查看玩家指南，了解服务器规则</li>
          <li>在游戏内输入服务器地址，加入冒险</li>
        </ol>
        <template #footer>
          需要帮助？请联系社区管理员。
        </template>
      </Card>
    </section>
  </div>
</template>

<style scoped>
.home {
  display: flex;
  flex-direction: column;
  gap: 36px;
}

.hero {
  display: grid;
  grid-template-columns: 1.2fr 0.8fr;
  align-items: center;
  gap: 32px;
  padding: 44px 36px;
  border: 1px solid var(--border);
  border-radius: 24px;
  background: linear-gradient(135deg, var(--accent-10), transparent 65%), var(--surface);
  box-shadow: var(--shadow);
  backdrop-filter: blur(14px);
}

.hero__badge {
  display: inline-block;
  padding: 4px 12px;
  border-radius: 999px;
  background: var(--accent-10);
  color: var(--accent);
  font-size: 12px;
  font-weight: 700;
  letter-spacing: 1px;
}

.hero h1 {
  margin: 16px 0 12px;
  font-size: clamp(30px, 5vw, 46px);
}

.hero p {
  max-width: 560px;
  font-size: 16px;
}

.hero__actions {
  display: flex;
  flex-wrap: wrap;
  gap: 12px;
  margin-top: 28px;
}

.hero__panel {
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  min-height: 240px;
  border: 1px solid var(--border);
  border-radius: 20px;
  background: var(--surface-strong);
  text-align: center;
  overflow: hidden;
}

.hero__orb {
  width: 92px;
  height: 92px;
  margin-bottom: 12px;
  border-radius: 22px;
  background: linear-gradient(135deg, #1e77f2, #1cc4fa);
  box-shadow: 0 12px 32px rgba(30, 119, 242, .35);
  transform: rotate(45deg);
}

.hero__panel p {
  color: var(--text);
  font-size: 18px;
  font-weight: 700;
  letter-spacing: 2px;
}

.hero__panel span {
  color: var(--text-muted);
  font-size: 13px;
}

.features h2,
.start h2 {
  margin-bottom: 16px;
  font-size: 22px;
}

.features__grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
  gap: 16px;
}

.start__steps {
  padding-left: 20px;
  color: var(--text-muted);
}

.latest-posts {
  position: relative;
  isolation: isolate;
  padding: 8px 10px 14px;
}

/* 柔和的背景垫层：无描边、无硬阴影，只从卡片下方轻轻透出 */
.latest-posts__backdrop {
  position: absolute;
  inset: 14px 2px 2px 18px;
  z-index: 0;
  border-radius: 26px;
  background:
    radial-gradient(120% 130% at 88% 0%, var(--accent-20), transparent 58%),
    linear-gradient(135deg, var(--accent-20), var(--accent-10) 42%, transparent 78%);
  opacity: 0.7;
  filter: blur(3px);
  transform: rotate(-0.35deg);
  pointer-events: none;
}

/* 在垫层外侧再晕开一层主题色光晕，让边缘与页面底色自然融合 */
.latest-posts::before {
  content: '';
  position: absolute;
  inset: 22px 8px 4px 26px;
  z-index: 0;
  border-radius: 32px;
  background: radial-gradient(60% 80% at 78% 28%, var(--accent-20), transparent 72%);
  filter: blur(22px);
  opacity: 0.8;
  pointer-events: none;
}

.latest-posts__card {
  position: relative;
  z-index: 1;
}

.latest-posts .latest-posts__card:hover {
  transform: none;
}

.latest-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  width: 100%;
}

.latest-head__title {
  display: flex;
  align-items: center;
  gap: 10px;
}

.latest-head__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 36px;
  height: 36px;
  border-radius: 10px;
  background: var(--accent-10);
  font-size: 20px;
}

.latest-head h3 {
  color: var(--text);
  font-size: 18px;
}

.latest-body {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.latest-sub {
  color: var(--text-muted);
  font-size: 13px;
}

.latest-list {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.latest-loading,
.latest-empty {
  padding: 28px 16px;
  color: var(--text-muted);
  font-size: 14px;
  text-align: center;
}

.latest-empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  border: 1px dashed var(--border);
  border-radius: 14px;
}

.latest-error {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 14px;
  border-radius: 10px;
  background: rgba(239, 68, 68, 0.1);
  color: #ef4444;
  font-size: 13px;
}

.start__steps li + li {
  margin-top: 8px;
}

@media (max-width: 860px) {
  .hero {
    grid-template-columns: 1fr;
    padding: 32px 24px;
  }

  .hero__panel {
    min-height: 180px;
  }
}

@media (max-width: 640px) {
  .latest-posts {
    padding: 6px 6px 10px;
  }

  .latest-posts__backdrop {
    inset: 10px 0 2px 10px;
    filter: blur(2px);
  }

  .latest-posts::before {
    inset: 16px 4px 2px 16px;
    filter: blur(16px);
  }

  .latest-head {
    flex-wrap: wrap;
    align-items: flex-start;
  }
}
</style>
