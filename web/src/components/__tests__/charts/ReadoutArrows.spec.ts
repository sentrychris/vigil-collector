import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { defineComponent, h } from "vue";
import { mount } from "@vue/test-utils";
import { findIconDefinition } from "@fortawesome/fontawesome-svg-core";
import "@/utilities/icons";
import NetworkTrafficChart from "../../charts/NetworkTrafficChart.vue";
import DiskIoChart from "../../charts/DiskIoChart.vue";

/** Stands in for <font-awesome-icon>, saying which icon it was asked for. */
const FontAwesomeIcon = defineComponent({
  props: { icon: { type: String, required: true } },
  setup: (props) => () => h("svg", { "data-icon": props.icon }),
});

class NoResizeObserver {
  observe() {}
  unobserve() {}
  disconnect() {}
}

describe("The live charts' readouts", () => {
  beforeEach(() => vi.stubGlobal("ResizeObserver", NoResizeObserver));
  afterEach(() => vi.unstubAllGlobals());

  const arrows = (component: unknown, props: Record<string, number>) => {
    const wrapper = mount(component as typeof NetworkTrafficChart, {
      props: props as { rx: number; tx: number },
      global: { components: { FontAwesomeIcon } },
    });
    // The SVG core draws only icons it is given as components: a plain
    // <i class="fa-solid …"> stays empty.
    expect(wrapper.find("i").exists()).toBe(false);
    return wrapper.findAll("svg[data-icon]").map((icon) => icon.attributes("data-icon"));
  };

  it("draw the network's in and out arrows as icons", () => {
    expect(arrows(NetworkTrafficChart, { rx: 2048, tx: 512 })).toEqual([
      "fa-solid fa-arrow-down",
      "fa-solid fa-arrow-up",
    ]);
  });

  it("draw the disks' read and write arrows as icons", () => {
    expect(
      arrows(DiskIoChart, { read: 1000, write: 24, readIops: 1, writeIops: 1 }),
    ).toEqual(["fa-solid fa-arrow-down", "fa-solid fa-arrow-up"]);
  });

  it("have both arrows in the icon library", () => {
    for (const iconName of ["arrow-down", "arrow-up"] as const) {
      expect(findIconDefinition({ prefix: "fas", iconName })).toBeDefined();
    }
  });
});
