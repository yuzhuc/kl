import React from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import "./styles.css";

const rootElement = document.documentElement;
rootElement.dataset.inputModality = "pointer";
const usePointerModality = () => {
  rootElement.dataset.inputModality = "pointer";
};
window.addEventListener("pointerdown", usePointerModality, true);
window.addEventListener("mousedown", usePointerModality, true);
window.addEventListener("touchstart", usePointerModality, true);
window.addEventListener("keydown", (event) => {
  if (event.key === "Tab") rootElement.dataset.inputModality = "keyboard";
}, true);

createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
