//! Das Fenster ohne Bildschirm, mit den erfundenen Geräten und Szenen aus den Bildern für die README.
use super::*;
use crate::scene::{Device, Hotkey, Scene};
use crate::shared::Choice;
use crate::test_folder::TestFolder;
use crate::{controller::button, example};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use place::{SMALLEST as SMALL, USUAL};
use std::sync::atomic::{AtomicBool, AtomicU32};
use std::sync::{Mutex, MutexGuard, mpsc::channel};
use std::time::Instant;

/// auf einem Bildschirm mit 1280 x 720 Punkten
const HD: [f32; 2] = [760.0, 620.0];

type Window = Harness<'static, App>;

/// Einstellungen gibt es im Programm nur einmal, deshalb kommen diese Tests nacheinander an die Reihe.
/// Ihr Ordner geht, bevor der nächste beginnt.
fn alone() -> (TestFolder, MutexGuard<'static, ()>) {
    static ONE: Mutex<()> = Mutex::new(());
    let one = ONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    (TestFolder::new("ui"), one)
}

/// Fragt nichts vom eigenen Rechner ab und schaltet nichts um.
fn window(size: [f32; 2]) -> Window {
    let file = TestFolder::path("ui").join("settings.json");
    let shared = Shared::new(file, Default::default(), channel().0);
    let (mut conf, now) = example();
    crate::scene::set_hotkey_ids(&mut conf.scenes);
    conf.update.off = true;
    *shared.conf() = conf;
    shared.set_taken(Vec::new());
    shared.end_question();
    shared.choose(None);
    shared.pose_switch(None);
    let mut window = Harness::builder().with_size(size).with_theme(egui::Theme::Light).build_eframe(move |cc| {
        let icon = egui::IconData { rgba: vec![0; 4], width: 1, height: 1 };
        let picture = Picture { path: PathBuf::new(), now, dialog: false, settings: false };
        let mut app = App::new(&cc.egui_ctx, shared, &icon, None, Some(picture));
        app.shot = None; // sonst endet der Test mit dem Bild
        app
    });
    window.run_steps(6);
    window
}

fn press<S>(window: &mut Harness<'static, S>, key: egui::Key) {
    window.key_press(key);
    window.run_steps(5);
}

fn click(window: &mut Window, label: &str) {
    window.get_by_label(label).click();
    window.run_steps(5);
}

/// Klick, Eingabetaste und Leertaste auf einem Knopf: Was davon hat einen Wechsel begonnen?
fn what_starts(window: &mut Window, label: &str) -> [bool; 3] {
    [None, Some(egui::Key::Enter), Some(egui::Key::Space)].map(|key| {
        window.state_mut().report = Some(Report { scene: String::new(), problems: Vec::new() });
        window.get_by_label(label).focus();
        window.run_steps(3);
        match key {
            None => click(window, label),
            Some(key) => press(window, key),
        }
        // mit einem neuen Wechsel geht die Meldung zum letzten
        window.state().report.is_none()
    })
}

fn focus<S>(window: &Harness<'static, S>) -> String {
    let focused = window.root().children_recursive().find(|node| node.is_focused());
    focused.and_then(|node| node.accesskit_node().label()).unwrap_or_default()
}

/// Was dort steht, so wie es vorgelesen wird.
fn texts<S>(window: &Harness<'static, S>) -> Vec<String> {
    let nodes = window.root().children_recursive();
    nodes.filter_map(|node| node.accesskit_node().value().or(node.accesskit_node().label())).collect()
}

fn says<S>(window: &Harness<'static, S>, part: &str) -> bool {
    texts(window).iter().any(|text| text.contains(part))
}

fn edit(window: &mut Window, index: usize) {
    let scene = window.state().shared.conf().scenes[index].clone();
    window.state_mut().draft = Some(Draft::new(Some(index), scene));
    window.run_steps(6);
}

fn draft(window: &Window) -> &Scene {
    &window.state().draft.as_ref().expect("der Dialog ist zu").scene
}

/// Alles, worauf man klicken kann, liegt ganz im Fenster.
fn assert_inside<S>(window: &Harness<'static, S>, size: [f32; 2], what: &str) {
    for node in window.root().children_recursive() {
        let role = format!("{:?}", node.accesskit_node().role());
        if node.accesskit_node().raw_bounds().is_none()
            || !["Button", "CheckBox", "RadioButton", "Label", "TextInput", "ComboBox"].contains(&&*role)
        {
            continue;
        }
        let place = node.rect();
        let name = node.accesskit_node().label().or(node.accesskit_node().value());
        assert!(place.left() >= -0.5 && place.right() <= size[0] + 0.5, "{what}: {role} {name:?} {place:?}");
    }
}

#[test]
fn a_long_name_leaves_the_buttons_in_the_window() {
    let _one = alone();
    let mut window = window(SMALL);
    {
        let scenes = &mut window.state().shared.conf().scenes;
        scenes[1].name = "Wohnzimmer mit Fernseher, Soundbar und Spielekonsole am großen Bildschirm".into();
        scenes[1].program = format!("steam://rungameid/{}/und-noch-viel-mehr", "1234567890".repeat(8));
        scenes[2].name = "Donaudampfschifffahrtsgesellschaft".repeat(4);
    }
    window.run_steps(5);
    assert_inside(&window, SMALL, "lange Namen");
}

#[test]
fn a_long_display_name_stays_in_the_window() {
    let _one = alone();
    for size in [SMALL, [640.0, 440.0], USUAL] {
        let mut window = window(size);
        edit(&mut window, 1);
        let scene = &mut window.state_mut().draft.as_mut().unwrap().scene;
        for monitor in &mut scene.layout {
            monitor.device.name = "Fernseher im Wohnzimmer über dem Kamin, zweiter Eingang".repeat(2);
        }
        window.run_steps(6);
        assert_inside(&window, size, "langer Monitorname");
    }
}

#[test]
fn every_dialog_fits_into_the_smallest_window() {
    let _one = alone();
    for (index, what) in [(1, "Szene bearbeiten"), (2, "Szene bearbeiten"), (9, "Einstellungen"), (8, "löschen")] {
        let mut window = window(SMALL);
        match index {
            9 => window.state_mut().is_setting = true,
            8 => window.state_mut().delete = Some(1),
            _ => edit(&mut window, index),
        }
        window.run_steps(6);
        assert_inside(&window, SMALL, what);
    }
}

/// Was in einen Dialog nicht passt, lässt sich rollen, die Knöpfe darunter bleiben zu sehen.
#[test]
fn the_buttons_of_every_dialog_stay_in_sight() {
    let _one = alone();
    for size in [SMALL, HD, USUAL] {
        for button in ["Speichern", "Schließen", "Löschen", "Verwerfen", "OK"] {
            let mut window = window(size);
            match button {
                "Speichern" => edit(&mut window, 1),
                "Schließen" => window.state_mut().is_setting = true,
                "Löschen" => window.state_mut().delete = Some(1),
                "Verwerfen" => window.state_mut().leaving = Some(Leaving::Dialog),
                _ => window.state_mut().note = Some("Hinweis, etwas länger. ".repeat(20)),
            }
            window.run_steps(6);
            let place = window.get_by_label(button).rect();
            assert!(place.top() > 0.0 && place.bottom() < size[1], "{button} bei {size:?}: {place:?}");
        }
    }
}

fn many() -> Choice {
    let named = |number| Scene { name: format!("Szene {number}"), ..Default::default() };
    Choice { scenes: (1..=12).map(named).collect(), controller: None }
}

#[derive(Default)]
struct Asked {
    chosen: usize,
    pressed: u16,
    answer: Option<Option<String>>,
}

fn choosing(size: [f32; 2], choice: Choice) -> Harness<'static, Asked> {
    let show = move |ui: &mut egui::Ui, state: &mut Asked| {
        let pressed = std::mem::take(&mut state.pressed);
        if state.answer.is_none() {
            let answer = ask::which_scene(ui.ctx(), &choice, &mut state.chosen, pressed, false);
            state.answer = answer.map(|scene| scene.map(|scene| scene.name));
        }
    };
    let set_up = |ctx: &egui::Context| look::set_up(ctx, look::Density::Normal);
    let mut window =
        Harness::builder().with_size(size).with_context_setup(set_up).build_ui_state(show, Asked::default());
    window.run_steps(5);
    window
}

#[test]
fn many_scenes_to_choose_from_can_all_be_reached() {
    for size in [SMALL, USUAL] {
        let mut window = choosing(size, many());
        let middle = |window: &Harness<'static, Asked>, name: &str| window.get_by_label(name).rect().center().y;
        assert!(middle(&window, "Nichts ändern") < size[1], "{size:?}");
        let title =
            window.root().children_recursive().find(|n| n.accesskit_node().value().as_deref() == Some("Welche Szene?"));
        assert!(title.unwrap().rect().top() > 0.0, "{size:?}");
        for _ in 0..11 {
            press(&mut window, egui::Key::ArrowDown);
        }
        window.run_steps(30);
        let place = middle(&window, "Szene 12");
        assert!(place > 0.0 && place < middle(&window, "Nichts ändern"), "{size:?}: {place}");
        press(&mut window, egui::Key::Enter);
        assert_eq!(window.state().answer, Some(Some("Szene 12".into())));
    }
}

#[test]
fn enter_chooses_the_scene_that_has_the_focus() {
    let mut window = choosing(USUAL, many());
    assert_eq!(focus(&window), "Szene 1");
    press(&mut window, egui::Key::Tab);
    press(&mut window, egui::Key::Tab);
    assert_eq!(focus(&window), "Szene 3");
    // der Controller geht von dort weiter
    window.state_mut().pressed = button::DOWN;
    window.run_steps(5);
    assert_eq!(focus(&window), "Szene 4");
    press(&mut window, egui::Key::Enter);
    assert_eq!(window.state().answer, Some(Some("Szene 4".into())));
}

#[test]
fn a_controller_chooses_too_and_escape_changes_nothing() {
    let mut window = choosing(USUAL, many());
    window.state_mut().pressed = button::DOWN;
    window.run_steps(5);
    window.state_mut().pressed = button::A;
    window.run_steps(5);
    assert_eq!(window.state().answer, Some(Some("Szene 2".into())));
    let mut window = choosing(USUAL, many());
    press(&mut window, egui::Key::Escape);
    assert_eq!(window.state().answer, Some(None));
}

#[test]
fn escape_goes_back_when_nothing_can_be_seen() {
    for (key, answer) in [(egui::Key::Escape, false), (egui::Key::Enter, true)] {
        let show = |ui: &mut egui::Ui, state: &mut Option<bool>| {
            if state.is_none() {
                *state = ask::can_see(ui.ctx(), 60, 0, false);
            }
        };
        let set_up = |ctx: &egui::Context| look::set_up(ctx, look::Density::Normal);
        let mut window = Harness::builder().with_context_setup(set_up).build_ui_state(show, None);
        window.run_steps(5);
        press(&mut window, key);
        assert_eq!(*window.state(), Some(answer), "{key:?}");
    }
}

#[test]
fn what_was_typed_is_not_lost_without_a_question() {
    let _one = alone();
    let mut window = window(USUAL);
    click(&mut window, "Neue Szene");
    press(&mut window, egui::Key::Escape);
    assert!(window.state().draft.is_none(), "nichts eingegeben, nichts zu fragen");
    click(&mut window, "Neue Szene");
    window.event(egui::Event::Text("Sofa".into()));
    window.run_steps(5);
    press(&mut window, egui::Key::Escape);
    assert_eq!(draft(&window).name, "Sofa");
    // Esc und Eingabetaste gehen beide zurück in den Dialog
    press(&mut window, egui::Key::Enter);
    assert_eq!(draft(&window).name, "Sofa");
    click(&mut window, "Abbrechen");
    click(&mut window, "Verwerfen");
    assert!(window.state().draft.is_none() && window.state().shared.conf().scenes.len() == 3);
}

/// Schon das Anzeigen rückt Monitore zurecht, das hat aber niemand eingegeben.
#[test]
fn a_scene_that_was_only_looked_at_closes_at_once() {
    let _one = alone();
    for index in 0..3 {
        let mut window = window(USUAL);
        window.state().shared.conf().scenes[index].layout[1].area.left += 700;
        edit(&mut window, index);
        press(&mut window, egui::Key::Escape);
        assert!(window.state().draft.is_none());
    }
}

fn close(window: &mut Window) -> bool {
    let viewport = window.input_mut().viewports.get_mut(&egui::ViewportId::ROOT).unwrap();
    viewport.events.push(egui::ViewportEvent::Close);
    window.step();
    let sent = window.output().viewport_output.values().flat_map(|viewport| &viewport.commands);
    let is_held = sent.into_iter().any(|command| matches!(command, egui::ViewportCommand::CancelClose));
    window.input_mut().viewports.get_mut(&egui::ViewportId::ROOT).unwrap().events.clear();
    window.run_steps(4);
    !is_held
}

#[test]
fn the_window_stays_until_the_question_is_answered() {
    let _one = alone();
    let mut window = window(USUAL);
    assert!(close(&mut window));
    click(&mut window, "Neue Szene");
    assert!(close(&mut window), "nichts eingegeben");
    window.event(egui::Event::Text("Sofa".into()));
    window.run_steps(5);
    assert!(!close(&mut window));
    click(&mut window, "Verwerfen");
    assert!(window.state().draft.is_none() && close(&mut window));
}

/// Verkleinert ruft eframe nur `logic` auf und nie `ui`. Zurück kommt, was das Programm dabei vom Fenster will.
fn close_hidden(window: &mut Window) -> Vec<egui::ViewportCommand> {
    use eframe::App as _;
    let info =
        egui::ViewportInfo { minimized: Some(true), events: vec![egui::ViewportEvent::Close], ..Default::default() };
    let input =
        egui::RawInput { viewports: [(egui::ViewportId::ROOT, info)].into_iter().collect(), ..Default::default() };
    let ctx = window.ctx.clone();
    let done = ctx.run_logic(&input, |ctx| window.state_mut().logic(ctx, &mut eframe::Frame::_new_kittest()));
    done.viewport_commands.into_values().flatten().collect()
}

/// Aus der Taskleiste lässt sich auch ein verkleinertes Fenster schließen.
#[test]
fn a_hidden_window_comes_back_to_ask() {
    let _one = alone();
    let mut window = window(USUAL);
    assert_eq!(close_hidden(&mut window), []);
    click(&mut window, "Neue Szene");
    assert_eq!(close_hidden(&mut window), [], "nichts eingegeben");
    window.event(egui::Event::Text("Sofa".into()));
    window.run_steps(5);
    let wanted = close_hidden(&mut window);
    for command in
        [egui::ViewportCommand::CancelClose, egui::ViewportCommand::Minimized(false), egui::ViewportCommand::Focus]
    {
        assert!(wanted.contains(&command), "{command:?} fehlt: {wanted:?}");
    }
    window.run_steps(5);
    assert!(says(&window, "Änderungen verwerfen?") && draft(&window).name == "Sofa");
    click(&mut window, "Verwerfen");
    assert_eq!(close_hidden(&mut window), []);
}

/// Sonst liefe die Frage nach dem Bild weiter, bis ihre Zeit um ist, und die nach der Szene bliebe stehen.
#[test]
fn closing_a_hidden_window_answers_what_it_asks() {
    let _one = alone();
    let mut window = window(USUAL);
    let shared = window.state().shared;
    let answered = shared.pose_question();
    shared.pose_choice(many());
    assert_eq!(close_hidden(&mut window), []);
    assert_eq!((answered.try_recv(), shared.choice().is_none()), (Ok(false), true));
    shared.end_question();
}

fn is_closing(window: &Window) -> bool {
    let mut sent = window.output().viewport_output.values().flat_map(|viewport| &viewport.commands);
    sent.any(|command| matches!(command, egui::ViewportCommand::Close))
}

/// Wer das Fenster schließt, statt zu antworten, sieht vielleicht nichts. Später fragt es niemanden mehr.
#[test]
fn closing_the_window_answers_what_it_asks() {
    let _one = alone();
    let mut window = window(USUAL);
    let shared = window.state().shared;
    let answered = shared.pose_question();
    window.run_steps(5);
    assert!(says(&window, "Ist alles gut zu sehen?"));
    assert!(close(&mut window));
    assert_eq!(answered.try_recv(), Ok(false));
    shared.end_question();
    shared.pose_choice(many());
    window.run_steps(5);
    assert!(close(&mut window) && shared.choice().is_none());
}

/// Ein Tastenkürzel wechselt, während jemand eine Szene bearbeitet.
#[test]
fn a_switch_in_between_leaves_the_draft_alone() {
    let _one = alone();
    let mut window = window(USUAL);
    let shared = window.state().shared;
    click(&mut window, "Neue Szene");
    window.event(egui::Event::Text("Sofa".into()));
    window.run_steps(5);
    window.state_mut().switching = Some("Wohnzimmer".into());
    let answered = shared.pose_question();
    window.run_steps(5);
    // das Fenster bleibt, und damit auch die Frage nach dem Bild
    assert!(!close(&mut window) && answered.try_recv().is_err());
    click(&mut window, "Weiter bearbeiten");
    click(&mut window, "So lassen");
    assert_eq!(answered.try_recv(), Ok(true));
    shared.end_question();
    window.state_mut().switching = None;
    window.run_steps(5);
    assert!(draft(&window).name == "Sofa" && !is_closing(&window));
}

/// Dieselbe Szene ist gerade offen, wenn jemand bestätigt, dass ein Bild da ist.
#[test]
fn saving_keeps_a_yes_that_came_in_between() {
    let _one = alone();
    let mut window = window(USUAL);
    edit(&mut window, 1);
    window.state().shared.conf().scenes[1].kept = true;
    window.state_mut().draft.as_mut().unwrap().scene.name = "Sofa".into();
    window.run_steps(5);
    click(&mut window, "Speichern");
    let scene = window.state().shared.conf().scenes[1].clone();
    assert!(scene.kept && scene.name == "Sofa");
    // so kennt der Desktop unter Wayland ihr Tastenkürzel weiter
    assert_eq!(scene.hotkey_id, "Wohnzimmer");
    // eine andere Anordnung muss sich erst bewähren
    edit(&mut window, 1);
    window.state_mut().draft.as_mut().unwrap().scene.layout[0].area.left += 100;
    window.run_steps(5);
    click(&mut window, "Speichern");
    assert!(!window.state().shared.conf().scenes[1].kept);
}

#[test]
fn a_scroll_bar_says_that_the_dialog_goes_on() {
    let _one = alone();
    let mut window = window(USUAL);
    edit(&mut window, 1);
    window.run_steps(20);
    let field = window.get_by_role_and_label(egui::accesskit::Role::TextInput, "Name").rect();
    let pal = look::pal_of(egui::Theme::Light);
    let is_bar = |shape: &egui::Shape| match shape {
        egui::Shape::Rect(bar) => {
            let beside = bar.rect.left() >= field.right() && bar.rect.width() < 12.0 && bar.rect.height() > 100.0;
            beside && contrast(pal.card.blend(bar.fill), pal.card) >= 3.0
        }
        _ => false,
    };
    assert!(window.output().shapes.iter().any(|shape| is_bar(&shape.shape)));
}

fn contrast(one: egui::Color32, other: egui::Color32) -> f32 {
    let light = |color| {
        let [r, g, b, _] = egui::Rgba::from(color).to_array();
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    };
    let (one, other) = (light(one), light(other));
    one.max(other) / one.min(other)
}

#[test]
fn a_name_or_hotkey_twice_is_mentioned_and_kept() {
    let _one = alone();
    let mut window = window(USUAL);
    let twice = window.state().shared.conf().scenes[0].clone();
    window.state().shared.conf().scenes[1].hotkey = twice.hotkey;
    window.state().shared.conf().scenes[1].name = twice.name.clone();
    edit(&mut window, 1);
    assert!(says(&window, "heißt genauso") && says(&window, "dasselbe Tastenkürzel"), "{:#?}", texts(&window));
    click(&mut window, "Speichern");
    let scenes = window.state().shared.conf().scenes.clone();
    assert_eq!((&scenes[1].name, scenes[1].hotkey), (&twice.name, twice.hotkey));
    edit(&mut window, 2);
    assert!(!says(&window, "heißt genauso") && !says(&window, "dasselbe Tastenkürzel"));
}

#[test]
fn a_hotkey_other_programs_need_is_mentioned() {
    let _one = alone();
    let mut window = window(USUAL);
    let copy = Hotkey { ctrl: true, key: 0x43, ..Default::default() };
    window.state().shared.conf().scenes[0].hotkey = Some(copy);
    edit(&mut window, 0);
    assert!(says(&window, "viele Programme"));
    click(&mut window, "Speichern");
    assert_eq!(window.state().shared.conf().scenes[0].hotkey, Some(copy));
}

#[test]
fn a_locked_save_says_why() {
    let _one = alone();
    let mut window = window(USUAL);
    let is_locked = |window: &Window| window.get_by_label("Speichern").accesskit_node().is_disabled();
    window.state_mut().draft = Some(Draft::new(None, Scene { sound: Some(Device::default()), ..Default::default() }));
    window.run_steps(5);
    assert!(is_locked(&window) && says(&window, "fehlt noch ein Name"), "{:#?}", texts(&window));
    window.state_mut().draft = Some(Draft::new(None, Scene { name: "Leer".into(), ..Default::default() }));
    window.run_steps(5);
    assert!(is_locked(&window) && says(&window, "ändert noch nichts"), "{:#?}", texts(&window));
    window.state_mut().draft.as_mut().unwrap().scene.program = "spiel.exe".into();
    window.run_steps(5);
    assert!(!is_locked(&window));
}

#[test]
fn tab_goes_through_a_card_from_left_to_right() {
    let _one = alone();
    let mut window = window(USUAL);
    window.get_by_label("„Schreibtisch“ löschen").focus();
    window.run_steps(2);
    let mut order = Vec::new();
    for _ in 0..4 {
        press(&mut window, egui::Key::Tab);
        order.push(focus(&window));
    }
    let of = |what: &str| format!("„Wohnzimmer“ {what}");
    assert_eq!(order, ["Wechseln zu „Wohnzimmer“".into(), of("nach oben"), of("bearbeiten"), of("löschen")]);
}

#[test]
fn no_sign_is_read_aloud() {
    let _one = alone();
    let mut window = window(USUAL);
    window.state_mut().now.sounds.clear();
    window.run_steps(5);
    let is_sign = |sign: char| ('\u{e000}'..='\u{f8ff}').contains(&sign);
    let read = texts(&window);
    assert!(!read.iter().any(|text| text.contains(is_sign)), "{read:#?}");
    for text in ["Hauptmonitor: Fernseher", "Ton: Fernseher (HDMI)", "Programm: VLC"] {
        assert!(read.iter().any(|read| read == text), "{text}: {read:#?}");
    }
}

#[test]
fn a_problem_can_be_closed() {
    let _one = alone();
    let mut window = window(SMALL);
    let problems = vec!["„Fernseher“ ist nicht da. Ist der Monitor angeschlossen und eingeschaltet?".into()];
    window.state_mut().report = Some(Report { scene: "Wohnzimmer".into(), problems });
    window.run_steps(5);
    assert!(says(&window, "Ist der Monitor angeschlossen"));
    assert_inside(&window, SMALL, "Meldung");
    click(&mut window, "Meldung schließen");
    assert!(!says(&window, "Ist der Monitor angeschlossen"));
}

#[test]
fn only_a_hotkey_that_exists_is_deleted_too() {
    let _one = alone();
    let mut window = window(USUAL);
    window.state().shared.conf().scenes[0].hotkey = None;
    for (index, has_hotkey) in [(0, false), (1, true)] {
        window.state_mut().delete = Some(index);
        window.run_steps(5);
        assert_eq!(says(&window, "mit ihrem Tastenkürzel"), has_hotkey);
    }
}

#[test]
fn arrow_keys_move_a_display() {
    let _one = alone();
    let mut window = window(USUAL);
    edit(&mut window, 0);
    window.get_by_role_and_label(egui::accesskit::Role::Image, "Zweiter Monitor").focus();
    window.run_steps(3);
    let area = |window: &Window| draft(window).layout.iter().find(|m| m.device.name == "Zweiter Monitor").unwrap().area;
    let before = area(&window);
    press(&mut window, egui::Key::ArrowDown);
    let down = area(&window);
    assert!(down.top > before.top && down.left == before.left, "{before:?} {down:?}");
    assert_eq!(focus(&window), "Zweiter Monitor");
    for _ in 0..40 {
        press(&mut window, egui::Key::ArrowLeft);
    }
    assert!(area(&window).right <= 0, "links neben dem anderen: {:?}", area(&window));
}

/// Ganz mit der Tastatur
#[test]
fn tab_reaches_the_displays_and_arrow_keys_stay_there() {
    let _one = alone();
    let mut window = window(USUAL);
    edit(&mut window, 2);
    let before = draft(&window).layout.clone();
    let name = before[0].device.name.clone();
    let is_there = |window: &Window| {
        let images = window.query_all_by_role(egui::accesskit::Role::Image);
        images.into_iter().any(|image| image.is_focused())
    };
    for _ in 0..20 {
        if is_there(&window) {
            break;
        }
        press(&mut window, egui::Key::Tab);
    }
    assert_eq!(focus(&window), name);
    press(&mut window, egui::Key::ArrowRight);
    assert_eq!(focus(&window), name);
    assert_ne!(draft(&window).layout, before);
}

/// WCAG 1.4.11: 3 für den Rand eines Monitors, der nicht der Hauptmonitor ist.
#[test]
fn every_display_stands_out_from_the_ground() {
    let _one = alone();
    let mut window = window(USUAL);
    edit(&mut window, 0);
    let place = window.get_by_role_and_label(egui::accesskit::Role::Image, "Zweiter Monitor").rect();
    let pal = look::pal_of(egui::Theme::Light);
    let edge = window.output().shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Rect(shape) if shape.rect == place.shrink(1.0) => Some(shape.stroke.color),
        _ => None,
    });
    assert!(contrast(edge.unwrap(), pal.back) >= 3.0);
    assert!(contrast(look::DARK.weak, look::DARK.back) >= 3.0);
}

#[test]
fn while_switching_nothing_else_can_be_started() {
    let _one = alone();
    let mut window = window(USUAL);
    let button = "Wechseln zu „Wohnzimmer“";
    let is_locked = |window: &Window| window.get_by_label(button).accesskit_node().is_disabled();
    assert!(!is_locked(&window));
    assert_eq!(what_starts(&mut window, button), [true; 3]);
    window.state_mut().switching = Some("Wohnzimmer".into());
    window.run_steps(3);
    assert!(is_locked(&window) && says(&window, "Wechselt zu „Wohnzimmer“"));
    assert_eq!(what_starts(&mut window, button), [false; 3]);
    window.state_mut().switching = None;
    window.run_steps(3);
    assert!(!is_locked(&window) && !says(&window, "Wechselt zu"));
}

/// Wer die Taste beim Wechseln zu lange hält, wechselt danach nicht gleich noch einmal.
#[test]
fn a_held_key_starts_only_one_switch() {
    let _one = alone();
    for button in ["Wechseln zu „Wohnzimmer“", "Letzten Wechsel rückgängig machen"] {
        for key in [egui::Key::Enter, egui::Key::Space] {
            let mut window = window(USUAL);
            window.state().shared.pose_wait(Scene::default());
            window.run_steps(3);
            window.get_by_label(button).focus();
            window.run_steps(3);
            let mut hold = |switching: Option<&str>| {
                window.state_mut().switching = switching.map(str::to_owned);
                window.state_mut().report = Some(Report { scene: String::new(), problems: Vec::new() });
                window.key_down(key);
                window.run_steps(3);
                window.state().report.is_none()
            };
            assert_eq!([None, Some("Wohnzimmer"), None].map(&mut hold), [true, false, false], "{button} {key:?}");
            window.key_up(key);
            window.run_steps(3);
            // Zeichnet das Fenster langsam, kommt die erste Wiederholung zusammen mit dem Drücken.
            window.state_mut().report = Some(Report { scene: String::new(), problems: Vec::new() });
            let press = |repeat| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat,
                modifiers: Default::default(),
            };
            window.input_mut().events.extend([press(false), press(true)]);
            window.step();
            assert!(window.state().report.is_none(), "{button} {key:?}");
            window.key_up(key);
            assert_eq!(what_starts(&mut window, button), [true; 3]);
        }
    }
}

/// Ein Wechsel dauert manchmal eine Minute. Solange zeichnet das Fenster nicht öfter als sonst.
#[test]
fn a_switch_does_not_draw_without_a_pause() {
    let _one = alone();
    let mut window = window(USUAL);
    let pause = |window: &Window| window.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    window.run_steps(30);
    let usual = pause(&window);
    window.state_mut().switching = Some("Wohnzimmer".into());
    window.run_steps(30);
    assert!(usual >= Duration::from_millis(100) && pause(&window) >= usual, "{usual:?} {:?}", pause(&window));
}

/// Wer mit der Tastatur wechselt, steht danach noch an derselben Stelle.
#[test]
fn a_switch_leaves_the_focus_where_it_is() {
    let _one = alone();
    for (button, next) in
        [("Wechseln zu „Wohnzimmer“", "„Wohnzimmer“ nach oben"), ("Letzten Wechsel rückgängig machen", "Einstellungen")]
    {
        let mut window = window(USUAL);
        window.state().shared.pose_wait(Scene::default());
        window.run_steps(3);
        window.get_by_label(button).focus();
        press(&mut window, egui::Key::Enter);
        window.state_mut().switching = Some("Wohnzimmer".into());
        window.run_steps(5);
        assert_eq!(focus(&window), button);
        window.state_mut().switching = None;
        let problems = vec!["„Fernseher (HDMI)“ ist nicht da, der Ton blieb unverändert.".into()];
        window.state_mut().report = Some(Report { scene: "Wohnzimmer".into(), problems });
        window.run_steps(5);
        assert_eq!(focus(&window), button);
        press(&mut window, egui::Key::Tab);
        assert_eq!(focus(&window), next);
    }
}

/// Der Name kommt vom Wechsel selbst, bis er vorbei ist.
#[test]
fn a_switch_shows_as_long_as_it_takes() {
    let _one = alone();
    let mut window = window(USUAL);
    let (shared, now, ctx) = (window.state().shared, window.state().now.clone(), window.ctx.clone());
    let look = move || Seen { now: now.clone(), limits: Limits::default(), autostart: false };
    window.state_mut().watch = Some(Watch::start(&ctx, watch::LOOK_AGAIN, look));
    shared.pose_switch(Some("Wohnzimmer"));
    window.run_steps(3);
    assert!(says(&window, "Wechselt zu „Wohnzimmer“"));
    shared.pose_switch(None);
    window.run_steps(3);
    assert!(!says(&window, "Wechselt zu"));
}

/// Fehlt nur noch ein Tongerät, geht es gleich weiter. Rückgängig machen ließe sich aber erst der Wechsel davor.
#[test]
fn whoever_waits_for_sound_may_choose_again() {
    let _one = alone();
    let mut window = window(USUAL);
    let shared = window.state().shared;
    let is_locked = |window: &Window, name| window.get_by_label(name).accesskit_node().is_disabled();
    shared.pose_wait(Scene::default());
    window.state_mut().switching = Some("Filmabend".into());
    window.run_steps(3);
    assert!(!is_locked(&window, "Wechseln zu „Wohnzimmer“"));
    assert!(is_locked(&window, "Letzten Wechsel rückgängig machen"));
    assert_eq!(what_starts(&mut window, "Wechseln zu „Wohnzimmer“"), [true; 3]);
    assert_eq!(what_starts(&mut window, "Letzten Wechsel rückgängig machen"), [false; 3]);
    window.state_mut().switching = None;
    window.run_steps(3);
    assert!(!is_locked(&window, "Letzten Wechsel rückgängig machen"));
    assert_eq!(what_starts(&mut window, "Letzten Wechsel rückgängig machen"), [true; 3]);
}

/// Unter Linux antwortet dabei ein anderes Programm, manchmal erst nach Sekunden.
#[test]
fn a_button_in_the_footer_does_not_stop_the_window() {
    static IS_ANSWERED: AtomicBool = AtomicBool::new(false);
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let _one = alone();
    let mut window = window(USUAL);
    let slow = || {
        COUNT.fetch_add(1, Relaxed);
        let started = Instant::now();
        while !IS_ANSWERED.load(Relaxed) && started.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        Err("Ging nicht".to_owned())
    };
    window.state_mut().limits.fixes = vec![("Das Symbol fehlt.", "Einschalten", slow)];
    window.run_steps(3);
    let started = Instant::now();
    click(&mut window, "Einschalten");
    assert!(started.elapsed() < Duration::from_secs(4) && !says(&window, "Ging nicht"));
    assert!(window.get_by_label("Einschalten").accesskit_node().is_disabled(), "zweimal braucht es niemand");
    what_starts(&mut window, "Einschalten");
    IS_ANSWERED.store(true, Relaxed);
    while !says(&window, "Ging nicht") {
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
        window.run_steps(1);
    }
    assert_eq!(COUNT.load(Relaxed), 1);
    click(&mut window, "OK");
    assert!(!window.get_by_label("Einschalten").accesskit_node().is_disabled());
}

/// Der längste Hinweis mit Knopf. In dieser Breite passt der Text noch in eine Zeile, der Knopf aber nicht mehr dahinter.
#[cfg(not(windows))]
#[test]
fn the_button_of_a_long_hint_stays_in_the_window() {
    let _one = alone();
    let [hint, button] = crate::system::EXTENSION_IS_OFF;
    for (hint, button) in [(hint.0, button.0), (hint.1, button.1)] {
        for width in [SMALL[0], 640.0, 760.0] {
            let size = [width, SMALL[1]];
            let mut window = window(size);
            window.state_mut().limits.fixes = vec![(hint, button, || Ok(()))];
            window.run_steps(5);
            assert_inside(&window, size, button);
        }
    }
}

/// Ob Q mit AltGr etwas schreibt, hängt von der Tastatur ab. Auf einer deutschen ist es das „@“.
#[cfg(windows)]
#[test]
fn a_hotkey_that_types_something_warns() {
    let _one = alone();
    let mut window = window(USUAL);
    let hotkey = Hotkey { ctrl: true, alt: true, key: b'Q'.into(), ..Default::default() };
    window.state().shared.conf().scenes[1].hotkey = Some(hotkey);
    edit(&mut window, 1);
    let sign = crate::system::keys::typed(hotkey);
    assert_eq!(says(&window, "AltGr"), sign.is_some());
    assert!(sign.is_none_or(|sign| says(&window, &format!("schreibt man „{sign}“"))));
}

#[test]
fn a_scene_whose_hotkey_does_not_work_says_so() {
    let _one = alone();
    let mut window = window(USUAL);
    let warnings =
        |window: &Window| texts(window).iter().filter(|text| text.contains(crate::system::no_hotkey())).count();
    assert_eq!(warnings(&window), 0);
    window.state().shared.set_taken(vec![0, 2]);
    window.run_steps(3);
    assert_eq!(warnings(&window), 2);
}

#[test]
fn a_window_someone_works_in_does_not_close_after_a_question() {
    let _one = alone();
    for is_working in [true, false] {
        let mut window = window(USUAL);
        if is_working {
            edit(&mut window, 0);
        }
        window.state_mut().only_to_ask = true;
        window.step();
        assert_eq!(is_closing(&window), !is_working);
        assert!(!window.state().only_to_ask);
    }
}

#[test]
fn without_a_tray_icon_the_window_does_not_mention_it() {
    let _one = alone();
    let mut window = window(USUAL);
    assert!(says(&window, "läuft im Infobereich weiter"));
    window.state_mut().limits.no_icon = true;
    window.run_steps(2);
    assert!(says(&window, "läuft weiter") && !says(&window, "Infobereich"));
}

/// Etwa ohne D-Bus
#[test]
fn a_program_that_ends_with_its_window_says_so() {
    let _one = alone();
    let mut window = window(USUAL);
    window.state_mut().limits.ends = true;
    window.run_steps(2);
    assert!(says(&window, "Das Programm endet") && !says(&window, "läuft"));
}

#[test]
fn devices_that_are_not_known_yet_are_not_missing() {
    let _one = alone();
    let mut window = window(USUAL);
    window.state_mut().now = Now::default();
    window.run_steps(2);
    assert!(says(&window, "ist gerade nicht da"));
    window.state_mut().is_known = false;
    window.run_steps(2);
    assert!(!says(&window, "ist gerade nicht da") && says(&window, "noch abgefragt"));
}

/// Die Eingabetaste schließt nur die Meldung, nicht auch den Dialog dahinter.
#[test]
fn enter_closes_one_window_at_a_time() {
    let _one = alone();
    let mut window = window(USUAL);
    window.state_mut().is_setting = true;
    window.run_steps(5);
    window.state_mut().note = Some("Nicht gespeichert".into());
    window.run_steps(5);
    press(&mut window, egui::Key::Enter);
    assert!(window.state().note.is_none() && window.state().is_setting);
}

/// Das Bild für die README zeigt eine Szene, an der nichts auszusetzen ist.
#[test]
fn the_picture_of_the_dialog_shows_no_warning() {
    let _one = alone();
    let mut window = window(USUAL);
    let app = window.state_mut();
    app.pose(Picture { path: PathBuf::new(), now: app.now.clone(), dialog: true, settings: false });
    app.shot = None;
    window.run_steps(6);
    assert!(!says(&window, "heißt genauso") && !says(&window, "dasselbe Tastenkürzel"));
}
