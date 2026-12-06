import { render } from "solid-js/web";
import { isTauri } from "./lib/tauri";
import "./index.css";
import App from "./App";

if (typeof document !== "undefined") {
  document.documentElement.dataset.host = isTauri ? "tauri" : "browser";
}

const root = document.getElementById("root");
if (root) {
  render(() => <App />, root);
}
