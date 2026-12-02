import { defineStore } from "pinia";

export const useLoadingStore = defineStore("loading", {
  state: () => ({
    loaded: false,
    error: false,
    message: "",
  }),
  actions: {
    /** Takes the overlay down (true) or puts it up (false). Either way,
     *  an error it showed is over. */
    toggle(value: boolean) {
      this.loaded = value;
      this.error = false;
      if (this.loaded) {
        this.setMessage("");
      }
    },
    setError(message?: string) {
      this.error = true;
      if (message) {
        this.setMessage(message);
      }
    },
    setMessage(value: string) {
      this.message = value;
    },
  },
});
