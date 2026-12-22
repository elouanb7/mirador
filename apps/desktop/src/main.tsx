import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource-variable/inter/wght.css";
// The charter, read straight from docs/charte: its tokens, then its components' styles.
import "@charter/tokens.css";
import "@charter/components/bundle.css";
import "./styles/app.css";
import "./styles/tower.css";
import "./styles/chat.css";
import "./styles/chat-hosted.css";
import "./styles/chat-tasks.css";
import "./styles/chat-launch.css";
import { App } from "./App";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
