const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const win = window.__TAURI__.window.getCurrentWindow();
const $ = (id) => document.getElementById(id);
const CONFIRM = "[[CONFIRM]]";

let session = null;
let shots = []; // { path, url } attached to the next message
document.body.classList.add("asleep"); // window starts hidden
let busy = false;
let answer = null; // { el, text }

function mood(m) { $("grinch").setAttribute("class", m); }

// blink on a timer instead of an infinite CSS animation: zero repaints between blinks
setInterval(() => {
  if (document.body.classList.contains("asleep")) return;
  const b = $("grinch").classList;
  b.add("blink");
  setTimeout(() => b.remove("blink"), 140);
}, 4000);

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
  answer.el.textContent = answer.text.replace(CONFIRM, "").trim();
  $("log").scrollTop = $("log").scrollHeight;
  mood("talking");
}

function describeTool(c) {
  const i = c.input || {};
  return `⚙ ${c.name}: ${i.command || i.url || i.query || i.pattern || i.file_path || ""}`;
}

function send(prompt, confirmed = false) {
  prompt = prompt.trim();
  if ((!prompt && !shots.length) || busy) return;
  const shown = prompt + (shots.length ? `  🖼×${shots.length}` : "");
  if (shots.length) {
    prompt = (prompt || "Что на скриншоте?") +
      "\n\nПриложенные изображения (посмотри их инструментом Read):\n" + shots.map((s) => s.path).join("\n");
    clearShots();
  }
  busy = true;
  $("confirm").hidden = true;
  $("log").innerHTML = ""; // bubble shows only the latest exchange; full history is in the terminal
  add("user", shown);
  answer = { el: add("bot", ""), text: "" };
  $("status").textContent = "думаю…";
  mood("thinking");
  invoke("ask", { prompt, session, confirmed }).catch((e) => done(String(e)));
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
  if (answer.text.includes(CONFIRM)) $("confirm").hidden = false;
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
// hidden WebView2 keeps painting, so stop all animations while the grinch is away
const sleep = (on) => document.body.classList.toggle("asleep", on);
listen("shown", () => { sleep(false); $("input").focus(); });
listen("hidden", () => sleep(true));

$("input").addEventListener("keydown", (e) => {
  if (e.key === "Enter") { send(e.target.value); e.target.value = ""; }
  // hold Space = push-to-talk; the OS key repeat is what tells a hold from a tap
  if (e.code === "Space" && e.repeat) {
    e.preventDefault();
    if (!listening && !busy) startListening();
  }
});
$("input").addEventListener("keyup", (e) => {
  if (e.code === "Space" && listening) stopListening();
});

let listening = false;
async function startListening() {
  listening = true;
  const input = $("input");
  input.value = input.value.replace(/ +$/, ""); // drop the spaces typed before the hold kicked in
  input.placeholder = "🎙 Слушаю… отпусти пробел";
  mood("listening");
  try { await invoke("rec_start"); } catch (err) { listening = false; voiceError(err); }
}
async function stopListening() {
  listening = false;
  const input = $("input");
  input.placeholder = "Распознаю…";
  mood("thinking");
  try {
    const text = await invoke("rec_stop");
    input.placeholder = "Что сделать?";
    mood("idle");
    if (text) { send((input.value + " " + text).trim()); input.value = ""; }
  } catch (err) { voiceError(err); }
}
function voiceError(err) {
  $("input").placeholder = "Что сделать?";
  add("user", "🎙");
  add("bot err", String(err));
  mood("error");
}
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") busy ? invoke("cancel") : (sleep(true), win.hide());
  if (e.ctrlKey && e.key.toLowerCase() === "n" && !busy) {
    session = null;
    clearShots();
    $("log").innerHTML = "";
    $("bubble").hidden = true;
    $("confirm").hidden = true;
    mood("idle");
  }
});
function renderShots() {
  $("shots").replaceChildren(...shots.map((s, i) => {
    const el = document.createElement("div");
    el.className = "shot";
    el.title = "Убрать";
    if (s.url) el.style.backgroundImage = `url(${s.url})`;
    else el.textContent = s.path.split(/[\\/]/).pop();
    el.onclick = () => { shots.splice(i, 1); renderShots(); };
    return el;
  }));
}
function clearShots() { shots.forEach((s) => s.url && URL.revokeObjectURL(s.url)); shots = []; renderShots(); }

// Ctrl+V a screenshot, like in the regular chat
$("input").addEventListener("paste", async (e) => {
  const files = [...e.clipboardData.files].filter((f) => f.type.startsWith("image/"));
  if (!files.length) return;
  e.preventDefault();
  for (const f of files) {
    const ext = f.type.split("/")[1].replace("jpeg", "jpg");
    try {
      const path = await invoke("save_image", new Uint8Array(await f.arrayBuffer()), { headers: { ext } });
      shots.push({ path, url: URL.createObjectURL(f) });
    } catch (err) { add("bot err", String(err)); }
  }
  renderShots();
});

// drop image files from Explorer onto the window
window.__TAURI__.webview.getCurrentWebview().onDragDropEvent(({ payload }) => {
  if (payload.type !== "drop") return;
  const imgs = payload.paths.filter((p) => /\.(png|jpe?g|gif|webp|bmp)$/i.test(p));
  if (!imgs.length) return;
  shots.push(...imgs.map((path) => ({ path })));
  renderShots();
  $("input").focus();
});

$("history").onclick = () => session && invoke("open_history", { session }).catch((e) => add("bot err", String(e)));
$("yes").onclick = () => send("Да, выполняй.", true);
$("no").onclick = () => send("Нет, не делай.");
$("grinch").addEventListener("mousedown", () => win.startDragging());
