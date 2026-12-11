mod capturer;
mod config;
mod input;
mod translator;
mod tray;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Listener, Manager};

use config::AppConfig;
use input::InputEvent;
use translator::{BubblePayload, TranslatorChain};

const BUBBLE_WIDTH: f64 = 340.0;
const BUBBLE_HEIGHT: f64 = 170.0;
const BUBBLE_MARGIN: f64 = 16.0;
const DEDUP_WINDOW: Duration = Duration::from_millis(500);
const FALLBACK_AUTO_CLOSE_MS: u64 = 8000;

static BUBBLE_VISIBLE: AtomicBool = AtomicBool::new(false);
static LAST_TEXT: Mutex<Option<String>> = Mutex::new(None);

fn chain() -> &'static TranslatorChain {
    static CHAIN: OnceLock<TranslatorChain> = OnceLock::new();
    CHAIN.get_or_init(TranslatorChain::new)
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let config = Arc::new(RwLock::new(AppConfig::load_or_create()));
            let (tx, rx) = std::sync::mpsc::channel::<InputEvent>();

            input::start_input_monitor(tx, config.clone());
            start_worker(app.handle().clone(), rx, config.clone());
            tray::create_tray(app.handle())?;
            register_frontend_events(app.handle().clone());

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to run quick-translate");
}

fn register_frontend_events(app: AppHandle) {
    let close_app = app.clone();
    app.listen("bubble://close", move |_| {
        hide_bubble(&close_app);
    });

    let retry_app = app.clone();
    app.listen("bubble://retry", move |_| {
        let Some(text) = LAST_TEXT.lock().ok().and_then(|g| g.clone()) else {
            return;
        };
        if let Some(w) = retry_app.get_webview_window("bubble") {
            let payload =
                tauri::async_runtime::block_on(chain().translate(&text, FALLBACK_AUTO_CLOSE_MS));
            let _ = retry_app.emit_to("bubble", "translate://result", payload);
            BUBBLE_VISIBLE.store(true, Ordering::Relaxed);
            let _ = w.show();
        }
    });
}

struct WorkerState {
    last: Option<(String, Instant)>,
}

fn start_worker(app: AppHandle, rx: Receiver<InputEvent>, config: Arc<RwLock<AppConfig>>) {
    let _ = std::thread::Builder::new()
        .name("drag-worker".into())
        .spawn(move || {
            let mut state = WorkerState { last: None };
            let mut last_mtime: Option<std::time::SystemTime> = None;
            while let Ok(event) = rx.recv() {
                // Pick up user edits to config.json lazily.
                if let Ok(mut cfg) = config.write() {
                    cfg.reload_if_changed(&mut last_mtime);
                }
                match event {
                    InputEvent::EscapePressed => {
                        if BUBBLE_VISIBLE.load(Ordering::Relaxed) {
                            hide_bubble(&app);
                        }
                    }
                    InputEvent::DragSelect { x, y } => {
                        handle_drag_select(&app, &config, &mut state, x, y);
                    }
                }
            }
        });
}

fn handle_drag_select(
    app: &AppHandle,
    config: &Arc<RwLock<AppConfig>>,
    state: &mut WorkerState,
    x: f64,
    y: f64,
) {
    let (excluded, auto_close_ms) = match config.read() {
        Ok(cfg) => (cfg.excluded_apps.clone(), cfg.auto_close_ms),
        Err(_) => (Vec::new(), FALLBACK_AUTO_CLOSE_MS),
    };

    // Exclusion check happens before any key simulation (C5).
    if let Some(process) = capturer::foreground_process_name() {
        if capturer::is_excluded(&excluded, &process) {
            return;
        }
    }

    let before = capturer::current_clipboard_text();
    let Some(raw_text) = capturer::capture_selection(before) else {
        return;
    };
    let text = config::truncate_chars(raw_text.trim(), AppConfig::max_text_chars());
    if text.trim().is_empty() {
        return;
    }

    // Duplicate guard: same text within the dedup window is skipped (C2).
    if let Some((last_text, at)) = state.last.as_ref() {
        if *last_text == text && at.elapsed() < DEDUP_WINDOW {
            return;
        }
    }
    state.last = Some((text.clone(), Instant::now()));
    if let Ok(mut guard) = LAST_TEXT.lock() {
        *guard = Some(text.clone());
    }

    // Bubble appears immediately with a loading state so perceived latency
    // stays low; the translation result replaces it when ready.
    if let Some(w) = app.get_webview_window("bubble") {
        let _ = app.emit_to(
            "bubble",
            "translate://pending",
            serde_json::json!({ "original": text, "auto_close_ms": auto_close_ms }),
        );
        position_bubble(&w, x, y);
        let _ = w.show();
        BUBBLE_VISIBLE.store(true, Ordering::Relaxed);

        let payload: BubblePayload =
            tauri::async_runtime::block_on(chain().translate(&text, auto_close_ms));
        let _ = app.emit_to("bubble", "translate://result", payload);
    }
}

fn position_bubble(window: &tauri::WebviewWindow, x: f64, y: f64) {
    let margin = BUBBLE_MARGIN as i32;
    let est_w = BUBBLE_WIDTH as i32 + margin * 2;
    let est_h = BUBBLE_HEIGHT as i32 + margin * 2;
    let fallback = tauri::PhysicalPosition::new((x as i32) + margin, (y as i32) + margin);

    let monitor = match window.current_monitor() {
        Ok(Some(m)) => m,
        _ => {
            let _ = window.set_position(fallback);
            return;
        }
    };
    let screen = monitor.size();
    let px = if (x as i32) + est_w > screen.width as i32 {
        (x as i32) - est_w
    } else {
        (x as i32) + margin
    };
    let py = if (y as i32) + est_h > screen.height as i32 {
        (y as i32) - est_h
    } else {
        (y as i32) + margin
    };
    let _ = window.set_position(tauri::PhysicalPosition::new(px.max(0), py.max(0)));
}

fn hide_bubble(app: &AppHandle) {
    BUBBLE_VISIBLE.store(false, Ordering::Relaxed);
    if let Some(w) = app.get_webview_window("bubble") {
        let _ = w.hide();
    }
}
