import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import App from "./App";
import MiniWindow from "./components/MiniWindow";

// React 19's development build records every component render with performance.measure() for
// DevTools. The timeline buffer is unbounded: with progress re-rendering the table four times a
// second it held over a million entries and crashed the WebView after about two hours. The app
// reads no measures; production React records none.
if (import.meta.env.DEV) {
  setInterval(() => performance.clearMeasures(), 10_000);
}

/** Which window this page is in; the main one when there is no Tauri (a browser). */
function windowLabel(): string {
  try {
    return getCurrentWindow().label;
  } catch {
    return "main";
  }
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    {windowLabel() === "mini" ? <MiniWindow /> : <App />}
  </React.StrictMode>,
);
