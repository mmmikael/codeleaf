import { mount } from "svelte";

import "./styles/app.css";

async function start() {
  if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) {
    const { installMocks } = await import("./dev/mockTauri");
    installMocks();
  }
  const { default: App } = await import("./App.svelte");
  mount(App, { target: document.getElementById("app")! });
}

void start();
