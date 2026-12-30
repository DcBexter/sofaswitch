//! Der Teil des Dialogs, in dem man Monitore ein- und ausschaltet und mit der Maus anordnet.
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
    let mut chosen = !scene.layout.is_empty();
    look::row(ui, t("Monitore", "Displays"), |ui| {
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
    });
    if !chosen {
        return;
    }
    agree(scene);
    for monitor in &mut scene.layout {
        look::row(ui, "", |ui| {
            ui.horizontal(|ui| {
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
            })
            .response
        });
    }
    look::row(ui, "", |ui| canvas(ui, &mut scene.layout));
}

fn mode(monitor: &Monitor) -> String {
    format!("{} × {}, {:.0} Hz", monitor.width, monitor.height, f64::from(monitor.rate) / 1000.0)
}

/// Die Monitore, die an sind, verkleinert. Beim Loslassen rastet ein gezogener an den anderen ein.
fn canvas(ui: &mut egui::Ui, all: &mut [Monitor]) -> egui::Response {
    let (frame, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), HEIGHT), egui::Sense::hover());
    let pal = look::pal(ui);
    let sizes = look::sizes(ui.ctx());
    ui.painter().rect_filled(frame, step::XS, pal.back);
    let areas = || all.iter().filter(|monitor| monitor.on).map(|monitor| monitor.area);
    let edge = |of: fn(Area) -> i32, pick: fn(i32, i32) -> i32| areas().map(of).reduce(pick).unwrap_or_default();
    let (left, top) = (edge(|area| area.left, i32::min), edge(|area| area.top, i32::min));
    let (right, bottom) = (edge(|area| area.right, i32::max), edge(|area| area.bottom, i32::max));
    let room = frame.shrink(step::M);
    let size = egui::vec2((right - left).max(1) as f32, (bottom - top).max(1) as f32);
    let scale = (room.width() / size.x).min(room.height() / size.y);
    let origin = room.center() - size * scale / 2.0;
    let on_screen = |area: Area| {
        let corner = egui::vec2((area.left - left) as f32, (area.top - top) as f32) * scale;
        egui::Rect::from_min_size(origin + corner, egui::vec2(area.width() as f32, area.height() as f32) * scale)
    };
    let mut dropped = None;
    for (at, monitor) in all.iter().enumerate().filter(|(_, monitor)| monitor.on) {
        let id = response.id.with(at);
        let mut place = on_screen(monitor.area);
        let hold = ui.interact(place, id, egui::Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab);
        let mut moved: egui::Vec2 = ui.data(|data| data.get_temp(id)).unwrap_or_default();
        if hold.dragged() {
            moved += hold.drag_delta();
            ui.data_mut(|data| data.insert_temp(id, moved));
        }
        if hold.drag_stopped() {
            ui.data_mut(|data| data.remove_temp::<egui::Vec2>(id));
            let away = moved / scale;
            dropped = Some((at, monitor.area.shifted(away.x.round() as i32, away.y.round() as i32)));
        }
        place = place.translate(moved).shrink(1.0);
        let painter = ui.painter().with_clip_rect(frame);
        let (fill, text) = if monitor.main { (pal.accent, pal.on_accent) } else { (pal.card, pal.text) };
        painter.rect(place, step::XS, fill, egui::Stroke::new(1.0, pal.line), egui::StrokeKind::Inside);
        let name = if monitor.main {
            format!("{} {}", icon::MONITOR, monitor.device.name)
        } else {
            monitor.device.name.clone()
        };
        let mut line =
            egui::text::LayoutJob::simple(name, egui::FontId::proportional(sizes.small), text, place.width() - step::S);
        line.wrap.max_rows = 2;
        line.halign = egui::Align::Center;
        let line = painter.layout_job(line);
        painter.galley(place.center() - egui::vec2(0.0, line.size().y / 2.0), line, text);
        hold.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &monitor.device.name));
    }
    if let Some((at, place)) = dropped {
        let others: Vec<Area> =
            all.iter().enumerate().filter(|(other, monitor)| *other != at && monitor.on).map(|(_, m)| m.area).collect();
        all[at].area = attach(place, &others);
    }
    response.on_hover_text(t(
        "Monitore mit der Maus so ziehen, wie sie wirklich stehen.",
        "Drag the displays with the mouse to match how they really stand.",
    ))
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
