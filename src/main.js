const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const win = window.__TAURI__.window.getCurrentWindow();
const $ = (id) => document.getElementById(id);

let session = null;
let busy = false;
let answer = null; // { el, text }

function mood(m) { $("grinch").setAttribute("class", m); }

function add(cls, text) {
  const el = document.createElement("div");
  el.className = cls;
  el.textContent = text;
  $("log").appendChild(el);
  $("bubble").hidden = false;
  $("log").scrollTop = $("log").scrollHeight;
  return el;
}

function addText(t) {
  answer.text += (answer.text ? "\n\n" : "") + t;
  answer.el.textContent = answer.text.trim();
  $("log").scrollTop = $("log").scrollHeight;
  mood("talking");
}

function describeTool(c) {
  const i = c.input || {};
  return `⚙ ${c.name}: ${i.command || i.url || i.query || i.pattern || i.file_path || ""}`;
}

function send(prompt) {
  prompt = prompt.trim();
  if (!prompt || busy) return;
  busy = true;
  add("user", prompt);
  answer = { el: add("bot", ""), text: "" };
  $("status").textContent = "думаю…";
  mood("thinking");
  invoke("ask", { prompt, session }).catch((e) => done(String(e)));
}

function done(errText) {
  busy = false;
  $("status").textContent = "";
  if (!answer.text && errText) {
    answer.el.className = "bot err";
    answer.el.textContent = errText.trim().split("\n").slice(-3).join("\n");
    mood("error");
    return;
  }
  mood("idle");
}

listen("agent-line", ({ payload }) => {
  let ev;
  try { ev = JSON.parse(payload); } catch { return; }
  if (ev.session_id) session = ev.session_id;
  if (ev.type === "assistant") {
    for (const c of ev.message?.content || []) {
      if (c.type === "text" && c.text) addText(c.text);
      if (c.type === "tool_use") { $("status").textContent = describeTool(c); mood("thinking"); }
    }
  } else if (ev.type === "result") {
    if (ev.is_error) answer.err = ev.result || (ev.errors || []).join(" ") || "ошибка";
    else if (!answer.text && ev.result) addText(ev.result);
  }
});

listen("agent-done", ({ payload }) => done(answer?.err || payload || (answer?.text ? "" : "Пустой ответ")));
listen("shown", () => $("input").focus());

$("input").addEventListener("keydown", (e) => {
  if (e.key === "Enter") { send(e.target.value); e.target.value = ""; }
});
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") busy ? invoke("cancel") : win.hide();
  if (e.ctrlKey && e.key.toLowerCase() === "n" && !busy) {
    session = null;
    $("log").innerHTML = "";
    $("bubble").hidden = true;
    mood("idle");
  }
});
$("grinch").addEventListener("mousedown", () => win.startDragging());
