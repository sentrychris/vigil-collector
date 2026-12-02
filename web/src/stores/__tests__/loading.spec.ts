import { describe, it, expect, beforeEach } from "vitest";
import { setActivePinia, createPinia } from "pinia";
import { useLoadingStore } from "../loading";

describe("Loading Store", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
  });

  it("loads", () => {
    const loading = useLoadingStore();

    expect(loading.loaded).toBe(false);
    loading.toggle(true);
    expect(loading.loaded).toBe(true);
  });

  it("drops an error once the overlay is taken down or starts again", () => {
    const loading = useLoadingStore();

    loading.setError("Unable to reach the system monitor. Trying again...");
    expect(loading.error).toBe(true);
    loading.toggle(false);
    expect(loading.error).toBe(false);

    loading.setError("Unable to reach the system monitor. Trying again...");
    loading.toggle(true);
    expect(loading.error).toBe(false);
    expect(loading.message).toBe("");
  });
});
