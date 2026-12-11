use rdev::{listen, Button, Event, EventType, Key};
use std::sync::mpsc::Sender;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use crate::config::AppConfig;

pub enum InputEvent {
    /// Left-button drag-select ended at physical screen coords (x, y).
    DragSelect { x: f64, y: f64 },
    /// Escape key pressed anywhere.
    EscapePressed,
}

/// Pure logic: a drag-select is a left-button press-release pair whose
/// displacement exceeds `threshold` pixels.
pub fn is_drag_select(press: (f64, f64), release: (f64, f64), threshold: f64) -> bool {
    let dx = press.0 - release.0;
    let dy = press.1 - release.1;
    (dx * dx + dy * dy).sqrt() > threshold
}

/// Spawn the global input hook thread. The `rdev::listen` call blocks and
/// dies on hook errors, so it is wrapped in a restart loop with panic
/// catching to keep the monitor alive for the whole app lifetime.
///
/// rdev only carries coordinates on MouseMove events, so the press/release
/// positions are taken from the most recent mouse move (the cursor always
/// emits a move before a button press/release at its current location).
pub fn start_input_monitor(tx: Sender<InputEvent>, config: Arc<RwLock<AppConfig>>) {
    let _ = std::thread::Builder::new()
        .name("input-monitor".into())
        .spawn(move || loop {
            let tx = tx.clone();
            let config = config.clone();
            let result = std::panic::catch_unwind(move || {
                let mut last_pos: Option<(f64, f64)> = None;
                let mut press_pos: Option<(f64, f64)> = None;
                let _ = listen(move |event: Event| match event.event_type {
                    EventType::MouseMove { x, y } => {
                        last_pos = Some((x, y));
                    }
                    EventType::ButtonPress(Button::Left) => {
                        press_pos = last_pos;
                    }
                    EventType::ButtonRelease(Button::Left) => {
                        if let (Some(press), Some(release)) = (press_pos, last_pos) {
                            let threshold = config
                                .read()
                                .map(|c| c.drag_threshold_px)
                                .unwrap_or(8.0);
                            if is_drag_select(press, release, threshold) {
                                let _ = tx.send(InputEvent::DragSelect {
                                    x: release.0,
                                    y: release.1,
                                });
                            }
                        }
                        press_pos = None;
                    }
                    EventType::KeyPress(Key::Escape) => {
                        let _ = tx.send(InputEvent::EscapePressed);
                    }
                    _ => {}
                });
            });
            if result.is_err() {
                eprintln!("[quick-translate] input monitor panicked, restarting");
            }
            std::thread::sleep(Duration::from_secs(1));
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn below_threshold_is_not_drag() {
        assert!(!is_drag_select((100.0, 100.0), (107.0, 100.0), 8.0));
    }

    #[test]
    fn at_threshold_is_not_drag() {
        assert!(!is_drag_select((0.0, 0.0), (8.0, 0.0), 8.0));
    }

    #[test]
    fn beyond_threshold_is_drag() {
        assert!(is_drag_select((0.0, 0.0), (9.0, 0.0), 8.0));
    }

    #[test]
    fn diagonal_drag_counts() {
        assert!(is_drag_select((0.0, 0.0), (6.0, 6.0), 8.0));
    }

    #[test]
    fn same_point_is_not_drag() {
        assert!(!is_drag_select((50.0, 60.0), (50.0, 60.0), 8.0));
    }

    #[test]
    fn long_drag_is_drag() {
        assert!(is_drag_select((0.0, 0.0), (400.0, 300.0), 8.0));
    }
}
