import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { inTauri } from "./lib/api";
import "./styles/base.css";
import "./styles/components.css";
import "./styles/stats.css";
import "./styles/record.css";
import "./styles/desk.css";
import "./styles/screens.css";
import "./styles/guide.css";

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);

// Browser preview only: lets a URL hash set up a screen for screenshots.
if (import.meta.env.DEV && !inTauri) void import("./lib/devHash").then((m) => m.applyDevHash());
