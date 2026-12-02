import { describe, expect, it } from "vitest";
import { AxiosError } from "axios";
import { HttpMaker } from "@/plugins/http";

describe("HttpMaker", () => {
  it("rejects with the request's own error when the collector can't be reached", async () => {
    const http = new HttpMaker();
    const failure = new AxiosError("Network Error", AxiosError.ERR_NETWORK);
    await expect(http.get("system", { adapter: () => Promise.reject(failure) })).rejects.toBe(
      failure,
    );
  });

  it("hands back the answer when the request works", async () => {
    const http = new HttpMaker();
    const answer = await http.get<{ ok: boolean }>("system", {
      adapter: async (config) => ({
        data: { ok: true },
        status: 200,
        statusText: "OK",
        headers: {},
        config,
      }),
    });
    expect(answer.data).toEqual({ ok: true });
  });
});
