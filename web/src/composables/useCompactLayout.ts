/**
 * Whether the dashboard should be the compact one.
 *
 * The full dashboard's window (Vigil's WebView2 window) first opens wide
 * enough for the full dashboard. Made narrower than ``FULL_FROM_PX``, it
 * shows a layout made for that: one tight column where everything fits
 * without scrolling. A browser always gets the full dashboard, whatever
 * its width.
 * (The small corner monitor, the compact window, is Vigil's own native
 * window and doesn't use this page.)
 */
import { computed, ref } from "vue";
import { useWindowFrame } from "./useWindowFrame";

/** The window width, in CSS pixels, from which the full dashboard has the
 *  room it needs for two columns. */
export const FULL_FROM_PX = 900;

const width = ref(typeof window === "undefined" ? FULL_FROM_PX : window.innerWidth);
let listening = false;

export function useCompactLayout() {
  const { framed } = useWindowFrame();
  if (framed.value && !listening) {
    listening = true;
    window.addEventListener("resize", () => {
      width.value = window.innerWidth;
    });
  }
  const compact = computed(() => framed.value && width.value < FULL_FROM_PX);
  return { compact };
}
