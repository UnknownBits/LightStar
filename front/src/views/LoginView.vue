<script lang="ts" setup>
import UButton from "@/components/u-button.vue";

</script>

<template>
  <div class="login">
    <form action="https://localhost:7036/login" method="post" target="_parent" class="form-example">
      <div class="form-example">
        <label for="name">Enter your name: </label>
        <input type="text" name="username" autocomplete="username webauthn" autofocus required>
      </div>
      <div class="form-example">
        <label for="email">Enter your email: </label>
        <input type="password" name="password" id="email" required />
      </div>
      <label for="remember-me">记住我</label>
      <input type="checkbox" id="remember-me" name="remember-me">
      <div class="form-example">
        <input type="submit" value="Login" />
      </div>
    </form>
  </div>
</template>

<style scoped>
.login {
  height: 50vh;
  width: 50vh;
}
</style>