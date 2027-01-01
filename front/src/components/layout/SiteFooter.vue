<template>
  <footer class="footer">
    <p>
      “Minecraft”以及“我的世界”为 Mojang Synergies AB 的商标，本站与 Mojang 以及 Microsoft 没有从属关系。
      © 2023 - 2025 UnknownBits · 由 LightStar Server 强力驱动。
    </p>
  </footer>
</template>

<style scoped>
.footer {
  padding: 20px 16px;
  border-top: 1px solid var(--border);
  background: var(--bar-bg);
  backdrop-filter: blur(16px);
  text-align: center;
}

.footer p {
  font-size: 12px;
  color: var(--text-muted);
}

@media (max-width: 760px) {
  .footer {
    padding: 16px 12px;
  }
}
</style>
