import { describe, it, expect } from "vitest";
import { mount } from "@vue/test-utils";
import DataTable from "../DataTable.vue";

describe("DataTable", () => {
  const testProps = {
    type: "horizontal",
    nested: false,
    data: [
      {
        pid: 634,
        username: "root",
        name: "Xorg",
        mem: 71.37,
      },
      {
        pid: 1493,
        username: "pi",
        name: "node",
        mem: 63.8,
      },
    ],
  };

  const getWrapper = () =>
    mount(DataTable, {
      props: testProps,
      global: {
        stubs: ["FontAwesomeIcon"],
      },
    });

  it("renders properly", () => {
    const testSubject = getWrapper();

    expect(testSubject.exists()).toBeTruthy();
    expect(testSubject.props()).toEqual(testProps);

    expect(testSubject.html()).toContain(`Pid</th>`);
    expect(testSubject.html()).toContain(`Username</th>`);
    expect(testSubject.html()).toContain(`Name</th>`);
    expect(testSubject.html()).toContain(`Mem</th>`);

    const cells = testSubject.findAll("td");
    expect(cells.map((c) => c.text())).toEqual([
      "634",
      "root",
      "Xorg",
      "71.37 MiB",
      "1493",
      "pi",
      "node",
      "63.80 MiB",
    ]);

    expect(cells[0].classes()).toContain("mono");
    expect(cells[3].classes()).toContain("mono");
    expect(cells[1].classes()).not.toContain("mono");
    expect(cells[2].classes()).not.toContain("mono");
  });

  const names = (wrapper: ReturnType<typeof getWrapper>) =>
    wrapper.findAll("tbody tr").map((row) => row.findAll("td")[2].text());

  it("starts in the order asked for", () => {
    const wrapper = mount(DataTable, {
      props: { ...testProps, data: [...testProps.data].reverse(), sortKey: "mem", sortOrder: "desc" },
      global: { stubs: ["FontAwesomeIcon"] },
    });

    expect(names(wrapper)).toEqual(["Xorg", "node"]);
  });

  it("keeps the user's sort when new data arrives", async () => {
    const wrapper = getWrapper();

    // Pressing a header sorts by it, the other way round from before.
    await wrapper.findAll("th")[0].trigger("click");
    expect(names(wrapper)).toEqual(["Xorg", "node"]);

    // A live reading: the same processes and one more, by memory.
    await wrapper.setProps({
      data: [
        { pid: 2001, username: "chris", name: "chrome", mem: 900 },
        ...testProps.data,
      ],
    });
    expect(names(wrapper)).toEqual(["Xorg", "node", "chrome"]);
  });

  it("draws an empty list as a table with no rows", () => {
    const wrapper = mount(DataTable, {
      props: { ...testProps, data: [] },
      global: { stubs: ["FontAwesomeIcon"] },
    });

    expect(wrapper.find("table").exists()).toBe(true);
    expect(wrapper.findAll("th")).toHaveLength(0);
    expect(wrapper.findAll("td")).toHaveLength(0);
  });
});
