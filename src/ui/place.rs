//! Wie groß das Fenster aufgeht. Full HD mit 150 % sind nur 1280 x 720 Punkte, und einen Teil davon nehmen Taskleiste und
//! Titelzeile. SofaSwitch merkt sich keine Größe, es gilt also jedes Mal diese.
#[cfg(windows)]
use crate::scene::Area;
use eframe::egui;

/// so groß, wenn Platz ist
pub const USUAL: [f32; 2] = [760.0, 720.0];
/// Kleiner lässt es sich nicht ziehen. Passt mit Taskleiste auch auf Full HD mit 200 %.
pub const SMALLEST: [f32; 2] = [560.0, 440.0];

pub fn sized(window: egui::ViewportBuilder) -> egui::ViewportBuilder {
    let window = window.with_min_inner_size(SMALLEST);
    // Unter Wayland weiß nur der Desktop, wie viel Platz ist. winit richtet sich danach, aber eframe überschreibt das, sobald
    // hier eine Größe steht. Ohne sind es höchstens 800 x 600.
    #[cfg(not(windows))]
    if crate::system::is_wayland() {
        return window;
    }
    window.with_inner_size(USUAL)
}

/// Vor dem ersten Bild: verkleinert und verschiebt das Fenster, bis es neben der Taskleiste ganz zu sehen ist.
#[cfg(windows)]
pub fn fit(cc: &eframe::CreationContext<'_>) {
    let Some(window) = cc.winit_window() else { return };
    let (Some(monitor), Ok(mut place)) = (window.current_monitor(), window.outer_position()) else { return };
    let corner = (monitor.position().x, monitor.position().y);
    let screens = crate::system::display::screens();
    let Some(screen) = screens.iter().find(|screen| (screen.whole.left, screen.whole.top) == corner) else { return };
    let (outer, mut inner) = (window.outer_size(), window.inner_size());
    let (width, height) = (outer.width as i32, outer.height as i32);
    let before = Area { left: place.x, top: place.y, right: place.x + width, bottom: place.y + height };
    let after = within(before, screen.work);
    if after != before {
        inner.width = inner.width.saturating_sub((width - after.width()) as u32);
        inner.height = inner.height.saturating_sub((height - after.height()) as u32);
        (place.x, place.y) = (after.left, after.top);
        let _ = window.request_inner_size(inner);
        window.set_outer_position(place);
    }
}

#[cfg(windows)]
fn within(outer: Area, work: Area) -> Area {
    let right = outer.left + outer.width().min(work.width());
    let bottom = outer.top + outer.height().min(work.height());
    let smaller = Area { right, bottom, ..outer };
    smaller.moved(smaller.center(), work)
}

/// Auf welchen Monitor das Fenster kommt, sagt der Desktop vorher nicht: Es zählt der kleinste.
#[cfg(not(windows))]
pub fn fit(cc: &eframe::CreationContext<'_>) {
    if crate::system::is_wayland() {
        return;
    }
    let Some(window) = cc.winit_window() else { return };
    let sizes = window.available_monitors().map(|monitor| {
        let (size, scale) = (monitor.size(), monitor.scale_factor() as f32);
        egui::vec2(size.width as f32, size.height as f32) / scale
    });
    let smallest = sizes.filter(|size| size.min_elem() > 0.0).reduce(egui::Vec2::min);
    let fitting = smallest.map_or(USUAL.into(), beside_the_bars);
    if fitting != USUAL.into() {
        cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(fitting));
    }
}

/// So viel nehmen Leisten und Titelzeile auf den fünf Desktops höchstens.
#[cfg(any(test, not(windows)))]
fn beside_the_bars(monitor: egui::Vec2) -> egui::Vec2 {
    const BARS: f32 = 100.0;
    (monitor - egui::vec2(0.0, BARS)).min(USUAL.into()).max(SMALLEST.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_fits_on_full_hd_at_150_and_200_percent() {
        for (monitor, size) in
            [([1920.0, 1080.0], USUAL), ([1280.0, 720.0], [760.0, 620.0]), ([960.0, 540.0], [760.0, 440.0])]
        {
            assert_eq!(beside_the_bars(monitor.into()), size.into(), "{monitor:?}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn it_ends_above_the_taskbar() {
        let area = |left, top, right, bottom| Area { left, top, right, bottom };
        let work = area(0, 0, 1920, 1008);
        // 760 x 720 Punkte bei 150 %, dort, wo Windows es von selbst hinstellt
        assert_eq!(within(area(78, 78, 1234, 1205), work), area(78, 0, 1234, 1008));
        // was schon passt, bleibt, wo es ist
        assert_eq!(within(area(10, 20, 900, 900), work), area(10, 20, 900, 900));
        // links vom Hauptmonitor, mit der Taskleiste oben
        let other = area(-1280, 48, 0, 720);
        assert_eq!(within(area(-300, 500, 476, 1251), other), area(-776, 48, 0, 720));
    }
}
