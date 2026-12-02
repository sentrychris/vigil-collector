<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch, watchEffect } from "vue";
import { RouterView, useRoute } from "vue-router";
import SiteNavbar from "./components/SiteNavbar.vue";
import SiteFooter from "./components/SiteFooter.vue";
import PageLoading from "@/components/PageLoading.vue";
import { useThemeStore } from "./stores/theme";
import { useControlStore } from "./stores/control";
import { useSystemStore } from "./stores/system";
import { useWindowFrame } from "@/composables/useWindowFrame";
import { useCompactLayout } from "@/composables/useCompactLayout";

const theme = useThemeStore();
theme.load();
const system = useSystemStore();

const route = useRoute();

// In the full dashboard's window the navbar is the window's title bar and
// the page scrolls beneath it (see "The full dashboard's window" in
// main.scss). Set before anything is drawn so the layout doesn't jump.
const { framed } = useWindowFrame();
if (framed.value) document.documentElement.classList.add("vigil-window");
// Made narrow, the window is tighter still: a slimmer bar and no footer
// (see useCompactLayout).
const { compact } = useCompactLayout();
watchEffect(() => document.documentElement.classList.toggle("vigil-compact", compact.value));
const body = ref<HTMLElement | null>(null);
// A new page starts at its top, as it would in a browser.
watch(
  () => route.name,
  () => body.value?.scrollTo({ top: 0 }),
);

// The compact window's theme button was used: follow it.
function followTheme(event: Event) {
  const name = (event as CustomEvent<unknown>).detail;
  if (name === "dark" || name === "light") theme.set(name);
}

// A page that is left stops the live feed and any try at opening it
// again. One the browser brings back from its back/forward cache starts
// again where it was.
let resumeFeed = false;
function pageHidden() {
  resumeFeed = system.running;
  system.stop();
}
function pageShown(event: PageTransitionEvent) {
  if (event.persisted && resumeFeed) {
    system.connect({ websocket: system.connectionType === "websocket" });
  }
}

onMounted(() => {
  window.addEventListener("vigil:theme", followTheme);
  window.addEventListener("pagehide", pageHidden);
  window.addEventListener("pageshow", pageShown);
  // Shows the Settings button where there is a control API to change
  // settings with.
  useControlStore().detect();
  // The page itself no longer scrolls there, so the part that does takes
  // the keyboard: Page Down and the arrow keys work without a click first.
  if (framed.value) body.value?.focus();
});
onBeforeUnmount(() => {
  window.removeEventListener("vigil:theme", followTheme);
  window.removeEventListener("pagehide", pageHidden);
  window.removeEventListener("pageshow", pageShown);
});
</script>

<template>
  <SiteNavbar />
  <!-- The overlay waits for the dashboard's first data; Settings has none
       to wait for. -->
  <PageLoading v-if="route.name === 'dashboard'" />
  <div ref="body" class="app-body" :tabindex="framed ? -1 : undefined">
    <main class="page-wrapper d-flex flex-column position-relative">
      <RouterView />
    </main>
    <SiteFooter />
  </div>
</template>
