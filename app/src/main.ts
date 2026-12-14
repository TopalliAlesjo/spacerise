import { mount } from "svelte";
import App from "./App.svelte";
import "./app.css";

const target = document.getElementById("app");
if (!target) {
  throw new Error("Missing #app root element");
}

// Apply the saved theme before the first paint to avoid a flash.
document.documentElement.dataset.theme = localStorage.getItem("theme") ?? "system";

async function start(root: HTMLElement) {
  // `npm run dev:mock` swaps the Rust backend for fake data (never in production builds).
  if (import.meta.env.MODE === "mock") {
    await import("./dev/mock");
  }
  mount(App, { target: root });
}

start(target);
