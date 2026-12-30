//! Der Teil des Dialogs, in dem man Monitore ein- und ausschaltet und mit Maus oder Tastatur anordnet.
use crate::layout::{Monitor, attach, devices, tidy};
use crate::scene::{Area, Scene};
use crate::text::{t, tf};
use eframe::egui;
use rust_bausteine::look::{self, icon, step};

const HEIGHT: f32 = 130.0;

/// Hält die Anordnung in sich stimmig: genau ein Hauptmonitor, und der ist an.
pub fn agree(scene: &mut Scene) {
    let all = &mut scene.layout;
    let wanted = scene.monitor.as_ref().and_then(|main| {
        let known = devices(all);
        let found = main.find(&known)?;
        known.iter().position(|device| device == found)
    });
    let main = wanted
        .or_else(|| all.iter().position(|monitor| monitor.main && monitor.on))
        .or_else(|| all.iter().position(|monitor| monitor.on));
    let Some(main) = main else { return };
    for (at, monitor) in all.iter_mut().enumerate() {
        monitor.main = at == main;
        monitor.on |= monitor.main;
    }
    tidy(all);
}

/// Was seit dem Speichern neu angeschlossen wurde, kommt dazu, wie es gerade ist.
pub fn add_new(layout: &mut Vec<Monitor>, now: &[Monitor]) {
    if layout.is_empty() {
        return;
    }
    let known = devices(now);
    let new = now.iter().filter(|monitor| {
        !layout.iter().any(|old| old.device.find(&known).is_some_and(|found| *found == monitor.device))
    });
    let new: Vec<Monitor> = new.map(|monitor| Monitor { main: false, ..monitor.clone() }).collect();
    layout.extend(new);
}

pub fn show(ui: &mut egui::Ui, scene: &mut Scene, now: &[Monitor]) {
    look::row(ui, t("Monitore", "Displays"), |ui| ui.horizontal_wrapped(|ui| choose(ui, scene, now)).inner);
    if scene.layout.is_empty() {
        return;
    }
    agree(scene);
    for monitor in &mut scene.layout {
        look::row(ui, "", |ui| ui.horizontal_wrapped(|ui| one(ui, monitor)).response);
    }
    look::row(ui, "", |ui| canvas(ui, &mut scene.layout));
    let help =
        t("Mit der Maus ziehen oder mit Tab und Pfeiltasten.", "Drag with the mouse, or use Tab and the arrow keys.");
    look::row(ui, "", |ui| ui.add(egui::Label::new(egui::RichText::new(help).weak()).wrap()));
}

/// Soll die Szene überhaupt Monitore ein- und ausschalten?
fn choose(ui: &mut egui::Ui, scene: &mut Scene, now: &[Monitor]) -> egui::Response {
    let mut chosen = !scene.layout.is_empty();
    let check = ui.add_enabled_ui(chosen || !now.is_empty(), |ui| {
        let check = ui.checkbox(&mut chosen, t("Ein- und ausschalten und anordnen", "Turn on and off and arrange"));
        if check.changed() {
            scene.layout = if chosen { now.to_vec() } else { Vec::new() };
        }
        check.on_hover_text(t(
            "Ohne Haken bleiben alle Monitore so, wie sie beim Wechseln gerade sind.",
            "Without the tick, all displays stay as they are when switching.",
        ))
    });
    if chosen
        && look::button(ui, t("Wie jetzt", "As now"))
            .on_hover_text(t(
                "Übernimmt Anordnung, Auflösung und Bildrate, wie sie gerade eingestellt sind.",
                "Takes over arrangement, resolution and refresh rate as they are set right now.",
            ))
            .clicked()
        && !now.is_empty()
    {
        scene.layout = now.to_vec();
        scene.monitor = now.iter().find(|monitor| monitor.main).map(|monitor| monitor.device.clone());
    }
    check.inner
}

fn one(ui: &mut egui::Ui, monitor: &mut Monitor) {
    let is_main = monitor.main;
    ui.add_enabled_ui(!is_main, |ui| {
        ui.checkbox(&mut monitor.on, &monitor.device.name)
            .on_disabled_hover_text(t("Der Hauptmonitor ist immer an.", "The main display is always on."));
    });
    ui.weak(match (is_main, monitor.on) {
        (true, _) => tf!("Hauptmonitor, {}", "Main display, {}", mode(monitor)),
        (_, true) => mode(monitor),
        _ => t("aus", "off").into(),
    });
}

fn mode(monitor: &Monitor) -> String {
    format!("{} × {}, {:.0} Hz", monitor.width, monitor.height, f64::from(monitor.rate) / 1000.0)
}

/// Der nächste Platz in dieser Richtung, an dem der Monitor wieder an einem anderen anliegt.
fn nudged(area: Area, (across, down): (i32, i32), others: &[Area]) -> Area {
    let step = (area.width().min(area.height()) / 8).max(1);
    let far = others.iter().map(|other| other.width() + other.height()).sum::<i32>() + area.width() + area.height();
    let places = (1..=far / step).map(|times| attach(area.shifted(across * step * times, down * step * times), others));
    let mut on = places.filter(|new| (new.left - area.left) * across + (new.top - area.top) * down > 0);
    on.next().unwrap_or(area)
}

/// Wohin die Pfeiltasten den Monitor schieben, der den Fokus hat.
fn direction(ui: &egui::Ui, monitor: &egui::Response) -> Option<(i32, i32)> {
    if !monitor.has_focus() {
        return None;
    }
    // sonst wandert mit den Pfeiltasten der Fokus weiter
    let arrows = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
    ui.memory_mut(|memory| memory.set_focus_lock_filter(monitor.id, arrows));
    let ways = [
        (egui::Key::ArrowLeft, (-1, 0)),
        (egui::Key::ArrowRight, (1, 0)),
        (egui::Key::ArrowUp, (0, -1)),
        (egui::Key::ArrowDown, (0, 1)),
    ];
    ui.input(|input| ways.into_iter().find(|way| input.key_pressed(way.0)).map(|way| way.1))
}

/// Wie weit ihn die Maus gerade gezogen hat, und ob sie ihn eben losgelassen hat.
fn dragged(ui: &egui::Ui, monitor: &egui::Response) -> (egui::Vec2, bool) {
    let mut moved: egui::Vec2 = ui.data(|data| data.get_temp(monitor.id)).unwrap_or_default();
    if monitor.dragged() {
        moved += monitor.drag_delta();
        ui.data_mut(|data| data.insert_temp(monitor.id, moved));
    }
    if monitor.drag_stopped() {
        ui.data_mut(|data| data.remove_temp::<egui::Vec2>(monitor.id));
    }
    (moved, monitor.drag_stopped())
}

/// Rechnet zwischen dem Desktop und dem verkleinerten Bild davon um.
struct Map {
    origin: egui::Pos2,
    corner: (i32, i32),
    scale: f32,
}

impl Map {
    fn new(room: egui::Rect, all: &[Monitor]) -> Self {
        let areas = || all.iter().filter(|monitor| monitor.on).map(|monitor| monitor.area);
        let edge = |of: fn(Area) -> i32, pick: fn(i32, i32) -> i32| areas().map(of).reduce(pick).unwrap_or_default();
        let corner = (edge(|area| area.left, i32::min), edge(|area| area.top, i32::min));
        let (right, bottom) = (edge(|area| area.right, i32::max), edge(|area| area.bottom, i32::max));
        let size = egui::vec2((right - corner.0).max(1) as f32, (bottom - corner.1).max(1) as f32);
        let scale = (room.width() / size.x).min(room.height() / size.y);
        Map { origin: room.center() - size * scale / 2.0, corner, scale }
    }

    fn on_screen(&self, area: Area) -> egui::Rect {
        let corner = egui::vec2((area.left - self.corner.0) as f32, (area.top - self.corner.1) as f32);
        let size = egui::vec2(area.width() as f32, area.height() as f32);
        egui::Rect::from_min_size(self.origin + corner * self.scale, size * self.scale)
    }
}

/// Die Monitore, die an sind, verkleinert. Beim Loslassen rastet ein gezogener an den anderen ein.
fn canvas(ui: &mut egui::Ui, all: &mut [Monitor]) -> egui::Response {
    let (frame, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), HEIGHT), egui::Sense::hover());
    ui.painter().rect_filled(frame, step::XS, look::pal(ui).back);
    let map = Map::new(frame.shrink(step::M), all);
    let mut dropped = None;
    for (at, monitor) in all.iter().enumerate().filter(|(_, monitor)| monitor.on) {
        let place = map.on_screen(monitor.area);
        let hold = ui.interact(place, response.id.with(at), egui::Sense::drag());
        let hold = hold.on_hover_cursor(egui::CursorIcon::Grab);
        let others =
            || all.iter().enumerate().filter(|(other, monitor)| *other != at && monitor.on).map(|(_, m)| m.area);
        let (moved, is_dropped) = dragged(ui, &hold);
        if is_dropped {
            let away = moved / map.scale;
            let place = monitor.area.shifted(away.x.round() as i32, away.y.round() as i32);
            dropped = Some((at, attach(place, &others().collect::<Vec<_>>())));
        } else if let Some(way) = direction(ui, &hold) {
            dropped = Some((at, nudged(monitor.area, way, &others().collect::<Vec<_>>())));
        }
        paint(&ui.painter().with_clip_rect(frame), ui, place.translate(moved).shrink(1.0), monitor, hold.has_focus());
        hold.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &monitor.device.name));
    }
    if let Some((at, area)) = dropped {
        all[at].area = area;
    }
    response
}

fn paint(painter: &egui::Painter, ui: &egui::Ui, place: egui::Rect, monitor: &Monitor, has_focus: bool) {
    let (pal, sizes) = (look::pal(ui), look::sizes(ui.ctx()));
    let (fill, text) = if monitor.main { (pal.accent, pal.on_accent) } else { (pal.card, pal.text) };
    let line = if has_focus { egui::Stroke::new(3.0, pal.text) } else { egui::Stroke::new(1.0, pal.weak) };
    painter.rect(place, step::XS, fill, line, egui::StrokeKind::Inside);
    let name =
        if monitor.main { format!("{} {}", icon::MONITOR, monitor.device.name) } else { monitor.device.name.clone() };
    let font = egui::FontId::proportional(sizes.small);
    let mut line = egui::text::LayoutJob::simple(name, font, text, place.width() - step::S);
    line.wrap.max_rows = 2;
    line.halign = egui::Align::Center;
    let line = painter.layout_job(line);
    painter.galley(place.center() - egui::vec2(0.0, line.size().y / 2.0), line, text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Device;

    fn monitor(name: &str, on: bool) -> Monitor {
        Monitor {
            device: Device { id: name.into(), name: name.into() },
            on,
            area: Area { left: 0, top: 0, right: 1920, bottom: 1080 },
            ..Default::default()
        }
    }

    #[test]
    fn there_is_always_one_main_monitor_and_it_is_on() {
        let mut scene = Scene { layout: vec![monitor("PC", true), monitor("TV", false)], ..Default::default() };
        crate::layout::park(&mut scene.layout);
        agree(&mut scene);
        assert!(scene.layout[0].main && !scene.layout[1].on);
        scene.monitor = Some(scene.layout[1].device.clone());
        agree(&mut scene);
        assert!(!scene.layout[0].main && scene.layout[1].main && scene.layout[1].on);
        // nebeneinander statt übereinander
        assert_ne!(scene.layout[0].area, scene.layout[1].area);
    }

    /// Mit den Pfeiltasten ist jede Seite zu erreichen, und nie verdeckt einer den anderen.
    #[test]
    fn arrow_keys_lead_all_the_way_around() {
        let main = Area { left: 0, top: 0, right: 2560, bottom: 1440 };
        let mut side = Area { left: 2560, top: 0, right: 4480, bottom: 1080 };
        for (way, is_there) in [
            ((-1, 0), (|side| side.right == 0) as fn(Area) -> bool),
            ((0, -1), |side| side.bottom == 0),
            ((1, 0), |side| side.left == 2560),
            ((0, 1), |side| side.top == 1440),
        ] {
            let mut last = side;
            while !is_there(side) {
                side = nudged(last, way, &[main]);
                assert_ne!(side, last, "{way:?}: bleibt stehen");
                assert_eq!(side, attach(side, &[main]), "liegt an");
                last = side;
            }
        }
    }

    #[test]
    fn new_monitors_join_only_a_chosen_layout() {
        let now = [monitor("PC", true), monitor("New", true)];
        let mut none = Vec::new();
        add_new(&mut none, &now);
        assert!(none.is_empty());
        let mut some = vec![monitor("PC", true), monitor("TV", false)];
        add_new(&mut some, &now);
        assert_eq!(some.iter().map(|m| m.device.name.as_str()).collect::<Vec<_>>(), ["PC", "TV", "New"]);
    }
}
