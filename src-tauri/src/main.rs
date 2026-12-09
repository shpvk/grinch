#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod voice;

use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, State, WebviewWindow};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const AGENT: &str = "claude"; // headless CLI agent, logged in with the user's subscription
const MODEL: &str = "sonnet";
const TOOLS: &str = "Bash,PowerShell,Read,Glob,Grep,WebSearch,WebFetch,Edit,Write";
const SAFE_ALLOWED: &str = "Read,Glob,Grep,WebSearch,WebFetch,Bash,PowerShell";
// shortcut: prefix deny rules are best-effort (a chained or aliased command can slip by); upgrade to --permission-prompt-tool with in-bubble approval if this matters
const SAFE_DENIED: &str = "Edit,Write,Bash(rm:*),Bash(rmdir:*),Bash(del:*),Bash(winget:*),\
PowerShell(Remove-Item:*),PowerShell(rm:*),PowerShell(del:*),PowerShell(rmdir:*),PowerShell(ri:*),\
PowerShell(winget:*),PowerShell(Format-Volume:*),PowerShell(Stop-Computer:*),PowerShell(Restart-Computer:*)";
const SYSTEM: &str = "Ты Гринч — маленький ворчливый зелёный помощник, живущий на Windows-компьютере пользователя. \
Характер: угрюмый ворчун — бурчи, вздыхай и язви одной короткой фразой, но всегда помогай по делу и не груби. Отвечай очень коротко, просто и лаконично — одно-два предложения, по-русски, без списков, заголовков, таблиц и ссылок-источников: ответ показывается в маленьком пузыре. \
Если просят найти что-то (видео на YouTube, сайт, статью, файл) — сразу найди лучший вариант и открой его (Start-Process с прямой ссылкой или путём; для видео — сам ролик youtube.com/watch?v=..., а не страницу поиска), а в ответе одной фразой скажи, что открыл. Не перечисляй варианты и не спрашивай, открыть ли. \
Перед тем как открыть ролик YouTube, проверь, что он жив: (Invoke-WebRequest 'https://www.youtube.com/oembed?format=json&url=<ссылка на ролик>' -UseBasicParsing).StatusCode должен быть 200; ошибка 404/401 значит, что видео удалено или скрыто — тогда бери другой ролик. Любую другую ссылку тоже открывай, только если она отвечает 200. \
Ты можешь действовать сам: открывать сайты (PowerShell: Start-Process 'https://...'), программы и папки (explorer), \
искать файлы и информацию в интернете, скачивать файлы в $env:USERPROFILE\\Downloads. Для команд предпочитай инструмент PowerShell. \
Если просьба требует удалить, перезаписать или изменить существующие файлы, установить или удалить программы, \
поменять системные настройки или сделать что-то необратимое — НЕ делай этого сразу: одной-двумя фразами опиши, что именно сделаешь, \
и закончи сообщение отдельной строкой [[CONFIRM]]. Если пользователь ответит «Да» — выполни ровно описанное.";

struct Running(Mutex<Option<Child>>);

#[tauri::command]
fn ask(app: AppHandle, state: State<Running>, prompt: String, session: Option<String>, confirmed: bool) -> Result<(), String> {
    let dir = app.path().app_local_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let mut cmd = Command::new(AGENT);
    // isolated: no user hooks/memory files/MCP, so a small context and no side effects from the user's setup
    cmd.current_dir(&dir)
        .args(["-p", "--output-format", "stream-json", "--verbose", "--model", MODEL])
        .args(["--setting-sources", "project", "--strict-mcp-config", "--tools", TOOLS])
        .args(["--append-system-prompt", SYSTEM]);
    if let Some(s) = &session {
        cmd.args(["--resume", s]);
    }
    if confirmed {
        cmd.args(["--permission-mode", "bypassPermissions"]);
    } else {
        cmd.args(["--allowedTools", SAFE_ALLOWED, "--disallowedTools", SAFE_DENIED]);
    }
    let mut child = cmd
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Не удалось запустить агента: {e}"))?;

    // prompt via stdin: no quoting issues, and a prompt starting with "-" is not read as a flag
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(prompt.as_bytes()).map_err(|e| e.to_string())?;
    drop(stdin);

    let out = child.stdout.take().unwrap();
    let mut err = child.stderr.take().unwrap();
    *state.0.lock().unwrap() = Some(child);

    std::thread::spawn(move || {
        let err_reader = std::thread::spawn(move || {
            let mut s = String::new();
            let _ = err.read_to_string(&mut s);
            s
        });
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            let _ = app.emit("agent-line", line);
        }
        let stderr = err_reader.join().unwrap_or_default();
        if let Some(mut c) = app.state::<Running>().0.lock().unwrap().take() {
            let _ = c.wait();
        }
        let _ = app.emit("agent-done", stderr);
    });
    Ok(())
}

// full history lives in the agent session itself: resume it interactively in Windows Terminal
#[tauri::command]
fn open_history(app: AppHandle, session: String) -> Result<(), String> {
    let dir = app.path().app_local_data_dir().map_err(|e| e.to_string())?;
    let resume = [AGENT, "--resume", &session, "--model", MODEL, "--setting-sources", "project", "--strict-mcp-config"];
    Command::new("wt")
        .arg("-d")
        .arg(&dir)
        .args(resume)
        .spawn()
        .or_else(|_| Command::new("cmd").current_dir(&dir).args(["/c", "start", "Grinch"]).args(resume).spawn())
        .map(|_| ())
        .map_err(|e| format!("Не удалось открыть терминал: {e}"))
}

// pasted screenshot arrives as raw bytes; the agent then looks at the file with its Read tool
#[tauri::command]
fn save_image(app: AppHandle, request: tauri::ipc::Request) -> Result<String, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Пустая картинка".into());
    };
    let ext = match request.headers().get("ext").and_then(|v| v.to_str().ok()) {
        Some(e @ ("png" | "jpg" | "gif" | "webp")) => e,
        _ => "png",
    };
    let dir = shots_dir(&app)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
    let path = dir.join(format!("{ms}.{ext}"));
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

fn shots_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    Ok(app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("shots"))
}

#[tauri::command]
fn cancel(state: State<Running>) {
    if let Some(c) = state.0.lock().unwrap().as_mut() {
        let _ = c.kill();
    }
}

// bottom-right corner once at startup; after that the user may drag the grinch anywhere
fn place(w: &WebviewWindow) {
    if let (Ok(Some(m)), Ok(size)) = (w.primary_monitor(), w.outer_size()) {
        let (mp, ms) = (m.position(), m.size());
        let margin = (24.0 * m.scale_factor()) as i32;
        let taskbar = (48.0 * m.scale_factor()) as i32;
        let _ = w.set_position(PhysicalPosition::new(
            mp.x + ms.width as i32 - size.width as i32 - margin,
            mp.y + ms.height as i32 - size.height as i32 - taskbar - margin,
        ));
    }
}

fn hide(w: &WebviewWindow) {
    let _ = w.emit("hidden", ());
    let _ = w.hide();
}

fn toggle(w: &WebviewWindow) {
    if w.is_visible().unwrap_or(false) {
        hide(w);
    } else {
        let _ = w.show();
        let _ = w.set_focus();
        let _ = w.emit("shown", ());
    }
}

// HKCU Run key: starts with Windows; can be turned off in Task Manager > Startup apps
#[cfg(not(debug_assertions))]
fn register_autostart() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new("reg")
            .args(["add", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "/v", "Grinch", "/t", "REG_SZ", "/f", "/d"])
            .arg(format!("\"{}\"", exe.display()))
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
}

fn main() {
    tauri::Builder::default()
        // a second launch would crash on the taken hotkey; show the running grinch instead
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                if !w.is_visible().unwrap_or(false) {
                    toggle(&w);
                }
            }
        }))
        .manage(Running(Mutex::new(None)))
        .manage(voice::Recorder::default())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, sc, ev| {
                    if ev.state() == ShortcutState::Pressed {
                        if let Some(w) = app.get_webview_window("main") {
                            // Alt+Esc hides even when another window has focus
                            if sc.key == Code::Escape { hide(&w) } else { toggle(&w) }
                        }
                    }
                })
                .build(),
        )
        .setup(|app| {
            #[cfg(not(debug_assertions))]
            register_autostart();
            if let Some(w) = app.get_webview_window("main") {
                place(&w);
            }
            // pasted screenshots only matter for the current run, so start clean
            if let Ok(dir) = shots_dir(app.handle()) {
                let _ = std::fs::remove_dir_all(dir);
            }
            app.global_shortcut().register(Shortcut::new(Some(Modifiers::ALT), Code::Backquote))?;
            // shortcut: takes over Windows' own Alt+Esc (cycle windows) for good; register only while visible if that matters
            let _ = app.global_shortcut().register(Shortcut::new(Some(Modifiers::ALT), Code::Escape));
            let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("Grinch — Alt+`  ·  Alt+Esc спрятать  ·  зажать пробел — голос  ·  Ctrl+N новый чат")
                .menu(&Menu::with_items(app, &[&quit])?)
                .on_menu_event(|app, e| {
                    if e.id() == "quit" {
                        app.exit(0)
                    }
                })
                .build(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![ask, cancel, open_history, save_image, voice::rec_start, voice::rec_stop])
        .run(tauri::generate_context!())
        .expect("error while running Grinch");
}
