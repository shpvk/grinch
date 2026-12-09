const { listen } = window.__TAURI__.event;
const win = window.__TAURI__.window.getCurrentWindow();
const $ = (id) => document.getElementById(id);

listen("shown", () => $("input").focus());

document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") win.hide();
});
$("grinch").addEventListener("mousedown", () => win.startDragging());
