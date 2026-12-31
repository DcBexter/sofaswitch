//! Sieht nach, was angeschlossen und eingestellt ist. In einem eigenen Thread, denn unter Linux antworten dabei andere
//! Programme, und solange stünde sonst das Fenster.
use crate::scene::{Limits, Now};
use crate::shared::Shared;
use crate::switch;
use crate::system::{self, autostart, sound};
use eframe::egui;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// So oft sieht das Fenster von selbst nach, solange es zu sehen ist.
pub const LOOK_AGAIN: Duration = Duration::from_secs(2);

pub struct Seen {
    pub now: Now,
    pub limits: Limits,
    pub autostart: bool,
}

struct Order {
    number: u64,
    /// Danach soll das Fenster gleich neu zeichnen.
    is_awaited: bool,
}

/// Sieht nur auf Auftrag nach, und die kommen beim Zeichnen. Ein verkleinertes Fenster zeichnet nicht, dann ruht auch das
/// hier. Endet mit dem Fenster.
pub struct Watch {
    orders: Sender<Order>,
    seen: Receiver<(u64, Seen)>,
    every: Duration,
    /// Der letzte Auftrag. Was davor abgefragt wurde, gilt nicht mehr.
    number: u64,
    /// Seine Antwort steht noch aus.
    is_looking: bool,
    ordered: Instant,
}

impl Watch {
    pub fn start(ctx: &egui::Context, every: Duration, look: impl Fn() -> Seen + Send + 'static) -> Self {
        let ((orders, wanted), (found, seen)) = (channel::<Order>(), channel());
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            sound::set_up_thread();
            while let Ok(mut order) = wanted.recv() {
                for newer in wanted.try_iter() {
                    order = Order { is_awaited: order.is_awaited || newer.is_awaited, ..newer };
                }
                if found.send((order.number, look())).is_err() {
                    return;
                }
                // Jedes Bild kostet Strom. Was das Fenster nebenbei bestellt, holt es sich deshalb erst mit dem nächsten.
                if order.is_awaited {
                    ctx.request_repaint();
                }
            }
        });
        let mut watch = Watch { orders, seen, every, number: 0, is_looking: false, ordered: Instant::now() };
        watch.look_now();
        watch
    }

    fn order(&mut self, is_awaited: bool) {
        self.number += 1;
        (self.is_looking, self.ordered) = (true, Instant::now());
        let _ = self.orders.send(Order { number: self.number, is_awaited });
    }

    /// Nicht erst in zwei Sekunden: Es hat sich etwas geändert.
    pub fn look_now(&mut self) {
        self.order(true);
    }

    /// Bei jedem Bild: das Neueste, falls es seit dem letzten Mal etwas gab. Bestellt auch die nächste Abfrage.
    pub fn take(&mut self) -> Option<Seen> {
        let new = self.seen.try_iter().filter(|(number, _)| *number == self.number).last().map(|(_, seen)| seen);
        self.is_looking &= new.is_none();
        let since = self.ordered.elapsed();
        if !self.is_looking && since >= self.every {
            // war das Fenster länger nicht zu sehen, steht darin noch der alte Stand
            self.order(since >= 2 * self.every);
        }
        new
    }

    /// Für das erste Bild. Dauert es länger, kommt das Fenster schon ohne.
    pub fn first(&mut self) -> Option<Seen> {
        let (_, seen) = self.seen.recv_timeout(Duration::from_millis(300)).ok()?;
        self.is_looking = false;
        Some(seen)
    }
}

pub fn look(shared: &Shared) -> Seen {
    let mut limits = system::limits();
    limits.ends = !shared.is_reachable();
    #[cfg(not(windows))]
    {
        limits.no_icon = !system::tray::is_visible();
    }
    Seen { now: switch::now(), limits, autostart: autostart::is_on() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::switch::fake::LONGEST;
    use std::time::Instant;

    fn seen(autostart: bool) -> Seen {
        Seen { now: Now::default(), limits: Limits::default(), autostart }
    }

    /// `pactl`, das nicht antwortet, hielt das Fenster an.
    #[test]
    fn a_query_that_hangs_holds_nobody() {
        let (answer, waits) = channel();
        let mut watch = Watch::start(&egui::Context::default(), LOOK_AGAIN, move || waits.recv().unwrap());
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
        let mut watch = Watch::start(&ctx, Duration::from_secs(1), || seen(true));
        let until = Instant::now() + Duration::from_secs(20);
        let wait = || {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(watch.first().is_some());
        // das Neuzeichnen kommt kurz nach der Antwort
        while !ctx.has_requested_repaint() {
            wait();
        }
        while ctx.has_requested_repaint() {
            // egui besteht darauf, dass jemand die Texturen abholt
            ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
            wait();
        }
        while watch.take().is_none() {
            wait();
        }
        std::thread::sleep(Duration::from_millis(50));
        assert!(!ctx.has_requested_repaint());
        watch.look_now();
        while !ctx.has_requested_repaint() {
            wait();
        }
    }

    /// Verkleinert zeichnet das Fenster nicht und holt nichts ab.
    #[test]
    fn nobody_looks_while_the_window_is_hidden() {
        let (looked, looks) = channel();
        let mut watch = Watch::start(&egui::Context::default(), Duration::from_millis(10), move || {
            looked.send(()).unwrap();
            seen(true)
        });
        let until = Instant::now() + Duration::from_secs(10);
        let mut found = 0;
        while found < 3 {
            found += usize::from(watch.take().is_some());
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        }
        // eine kann noch unterwegs sein
        std::thread::sleep(Duration::from_millis(100));
        looks.try_iter().count();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(looks.try_iter().count(), 0);
        // wieder zu sehen: Das Neueste kommt gleich
        watch.take();
        assert!(looks.recv_timeout(Duration::from_secs(10)).is_ok());
    }

    /// Dauert eine Abfrage länger als die Pause bis zur nächsten, stauten sich sonst die Aufträge.
    #[test]
    fn a_slow_query_is_not_ordered_twice() {
        let (answer, waits) = channel();
        let mut watch = Watch::start(&egui::Context::default(), Duration::ZERO, move || waits.recv().unwrap());
        assert!(watch.take().is_none() && watch.take().is_none());
        assert_eq!(watch.number, 1);
        (0..2).for_each(|_| answer.send(seen(true)).unwrap());
        let until = Instant::now() + LONGEST;
        while watch.take().is_none() {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(watch.number, 2, "danach die nächste");
    }

    #[test]
    fn what_was_seen_before_a_change_does_not_count() {
        let ((answer, waits), (begun, has_begun)) = (channel(), channel());
        let mut watch = Watch::start(&egui::Context::default(), LOOK_AGAIN, move || {
            begun.send(()).unwrap();
            waits.recv().unwrap()
        });
        has_begun.recv_timeout(LONGEST).unwrap();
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
