//! Sieht nach, was angeschlossen und eingestellt ist. In einem eigenen Thread, denn unter Linux antworten dabei andere
//! Programme, und solange stünde sonst das Fenster.
use crate::scene::{Limits, Now};
use crate::switch;
use crate::system::{self, autostart, sound};
use eframe::egui;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

/// So oft sieht das Fenster von selbst nach.
pub const LOOK_AGAIN: Duration = Duration::from_secs(2);

pub struct Seen {
    pub now: Now,
    pub limits: Limits,
    pub autostart: bool,
}

/// Endet mit dem Fenster.
pub struct Watch {
    orders: Sender<u64>,
    seen: Receiver<(u64, Seen)>,
    /// Was vor dem letzten Auftrag abgefragt wurde, gilt nicht mehr.
    order: u64,
}

impl Watch {
    pub fn start(ctx: &egui::Context, every: Duration, look: impl Fn() -> Seen + Send + 'static) -> Self {
        let ((orders, wanted), (found, seen)) = (channel::<u64>(), channel());
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            sound::set_up_thread();
            let (mut order, mut is_awaited) = (0, true);
            while found.send((order, look())).is_ok() {
                // Was das Fenster nicht bestellt hat, holt es sich mit dem nächsten Bild.
                if is_awaited {
                    ctx.request_repaint();
                }
                match wanted.recv_timeout(every) {
                    Ok(new) => (order, is_awaited) = (wanted.try_iter().last().unwrap_or(new), true),
                    Err(RecvTimeoutError::Timeout) => is_awaited = false,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        });
        Watch { orders, seen, order: 0 }
    }

    /// Nicht erst in zwei Sekunden: Es hat sich etwas geändert.
    pub fn look_now(&mut self) {
        self.order += 1;
        let _ = self.orders.send(self.order);
    }

    /// Das Neueste, falls es seit dem letzten Mal etwas gab.
    pub fn take(&self) -> Option<Seen> {
        self.seen.try_iter().filter(|(order, _)| *order == self.order).last().map(|(_, seen)| seen)
    }

    /// Für das erste Bild. Dauert es länger, kommt das Fenster schon ohne.
    pub fn first(&self) -> Option<Seen> {
        self.seen.recv_timeout(Duration::from_millis(300)).ok().map(|(_, seen)| seen)
    }
}

pub fn look() -> Seen {
    #[cfg_attr(windows, expect(unused_mut, reason = "Windows zeigt das Symbol immer"))]
    let mut limits = system::limits();
    #[cfg(not(windows))]
    {
        limits.no_icon = !system::tray::is_visible();
    }
    Seen { now: switch::now(), limits, autostart: autostart::is_on() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn seen(autostart: bool) -> Seen {
        Seen { now: Now::default(), limits: Limits::default(), autostart }
    }

    /// `pactl`, das nicht antwortet, hielt das Fenster an.
    #[test]
    fn a_query_that_hangs_holds_nobody() {
        let (answer, waits) = channel();
        let watch = Watch::start(&egui::Context::default(), LOOK_AGAIN, move || waits.recv().unwrap());
        let started = Instant::now();
        assert!(watch.first().is_none() && watch.take().is_none());
        assert!(started.elapsed() < Duration::from_secs(2));
        answer.send(seen(true)).unwrap();
        assert!(watch.first().is_some_and(|seen| seen.autostart));
    }

    /// Jedes Bild kostet Strom. Eine Abfrage nebenbei löst deshalb keines aus, eine bestellte schon.
    #[test]
    fn only_an_ordered_query_draws_at_once() {
        let ctx = egui::Context::default();
        let (looked, looks) = channel();
        let mut watch = Watch::start(&ctx, Duration::from_millis(10), move || {
            looked.send(()).unwrap();
            seen(true)
        });
        let wait = |times: usize| looks.iter().take(times).count();
        wait(3);
        while ctx.has_requested_repaint() {
            // egui besteht darauf, dass jemand die Texturen abholt
            ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
        }
        wait(looks.try_iter().count() + 3);
        assert!(!ctx.has_requested_repaint());
        watch.look_now();
        let until = Instant::now() + Duration::from_secs(10);
        while !ctx.has_requested_repaint() {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn what_was_seen_before_a_change_does_not_count() {
        let (answer, waits) = channel();
        let mut watch = Watch::start(&egui::Context::default(), LOOK_AGAIN, move || waits.recv().unwrap());
        watch.look_now();
        answer.send(seen(false)).unwrap();
        answer.send(seen(true)).unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        let found = loop {
            if let Some(seen) = watch.take() {
                break seen;
            }
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(found.autostart);
    }
}
