import React from "react";
import ReactDOM from "react-dom/client";
import "@fontsource-variable/inter/index.css";
import "@fontsource-variable/jetbrains-mono/index.css";
import "./styles.css";
import App from "./App";
import { ConfirmHost } from "./components/ConfirmDialog";
import { StoreProvider } from "./store";

async function boot() {
  // Plain-browser preview during development: fake the backend.
  if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) {
    (await import("./devMock")).install();
  }
  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
      <StoreProvider>
        <App />
        <ConfirmHost />
      </StoreProvider>
    </React.StrictMode>,
  );
}

boot();
