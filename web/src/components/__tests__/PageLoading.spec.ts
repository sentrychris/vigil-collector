import { describe, it, vi, expect } from "vitest";
import { mount } from "@vue/test-utils";
import { createTestingPinia } from "@pinia/testing";
import PageLoading from "../PageLoading.vue";
import { useLoadingStore } from "@/stores/loading";

describe("PageLoading", () => {
  const getWrapper = () =>
    mount(PageLoading, {
      global: {
        plugins: [
          createTestingPinia({
            createSpy: vi.fn,
            stubActions: false,
          }),
        ],
        stubs: ["FontAwesomeIcon"],
      },
    });

  it("renders properly", () => {
    const testSubject = getWrapper();
    expect(testSubject.exists()).toBeTruthy();
  });

  it("shows an error until data arrives, then goes", async () => {
    const testSubject = getWrapper();
    const loader = useLoadingStore();

    loader.setError("Unable to reach the system monitor. Trying again...");
    await testSubject.vm.$nextTick();
    expect(testSubject.find(".loader").exists()).toBe(false);
    expect(testSubject.text()).toContain("Unable to reach the system monitor");

    loader.toggle(true);
    await testSubject.vm.$nextTick();
    expect(testSubject.find("#loading").exists()).toBe(false);
  });
});
