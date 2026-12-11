use alloc::sync::Arc;
use core::cell::Cell;
use core::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};

use tray_icon::dpi::PhysicalPosition;
use tray_icon::menu::{MenuEvent, MenuId};
use tray_icon::{MouseButton, MouseButtonState, Rect, TrayIconEvent, TrayIconId};

use super::{
    NOTIFICATION_AREA, Shell, SystemTray, Tray as _, TrayCommand, icon_handler, image, menu_handler,
};
use crate::system::wake::Wake;

fn counting() -> (Wake, Arc<AtomicUsize>) {
    let count = Arc::new(AtomicUsize::new(0));
    let shared = Arc::clone(&count);
    let wake = Wake::new(move || {
        let _before = shared.fetch_add(1, Ordering::Relaxed);
    });
    (wake, count)
}

fn click(button: MouseButton, button_state: MouseButtonState) -> TrayIconEvent {
    TrayIconEvent::Click {
        id: TrayIconId::new("tray"),
        position: PhysicalPosition::new(0.0_f64, 0.0_f64),
        rect: Rect::default(),
        button,
        button_state,
    }
}

fn drained(commands: &Receiver<TrayCommand>) -> Vec<TrayCommand> {
    commands.try_iter().collect()
}

#[test]
fn the_menu_items_show_the_window_or_exit_and_wake_the_app() {
    let (sender, commands) = mpsc::channel();
    let (wake, woken) = counting();
    let handler = menu_handler(MenuId::new("show"), MenuId::new("exit"), sender, wake);
    handler(MenuEvent { id: MenuId::new("show") });
    handler(MenuEvent { id: MenuId::new("exit") });
    handler(MenuEvent { id: MenuId::new("somebody else's") });
    assert_eq!(drained(&commands), [TrayCommand::Show, TrayCommand::Exit]);
    assert_eq!(woken.load(Ordering::Relaxed), 2);
}

#[test]
fn a_left_click_on_the_icon_shows_the_window_and_nothing_else_does() {
    let (sender, commands) = mpsc::channel();
    let (wake, woken) = counting();
    let handler = icon_handler(sender, wake);
    handler(click(MouseButton::Left, MouseButtonState::Down));
    handler(click(MouseButton::Right, MouseButtonState::Up));
    handler(TrayIconEvent::Enter {
        id: TrayIconId::new("tray"),
        position: PhysicalPosition::new(0.0_f64, 0.0_f64),
        rect: Rect::default(),
    });
    assert_eq!(drained(&commands), []);
    handler(click(MouseButton::Left, MouseButtonState::Up));
    assert_eq!(drained(&commands), [TrayCommand::Show]);
    assert_eq!(woken.load(Ordering::Relaxed), 1);
}

#[test]
fn a_command_for_an_app_that_has_gone_is_dropped() {
    let (sender, commands) = mpsc::channel();
    drop(commands);
    let (wake, woken) = counting();
    icon_handler(sender, wake)(click(MouseButton::Left, MouseButtonState::Up));
    assert_eq!(woken.load(Ordering::Relaxed), 1);
}

#[test]
fn icon_pixels_of_the_wrong_size_are_reported() {
    let error = image(vec![0; 3], 32).expect_err("three bytes are no 32 x 32 image");
    assert!(error.starts_with("could not create the tray icon: "), "{error}");
}

#[test]
fn a_tray_icon_with_pixels_of_the_wrong_size_does_not_start() {
    let (wake, _woken) = counting();
    let error =
        SystemTray::start(NOTIFICATION_AREA, "everything test", vec![0; 3], 32, &wake).err();
    let message = error.expect("three bytes are no 32 x 32 image");
    assert!(message.starts_with("could not create the tray icon: "), "{message}");
}

// An icon that only keeps whether it is shown, in a notification area that adds nothing.
fn quiet() -> Shell<Cell<Option<bool>>, &'static str> {
    let display = |icon: &Cell<Option<bool>>, shown| {
        icon.set(Some(shown));
        Ok(())
    };
    (|_builder| Ok(Cell::new(None)), display)
}

#[test]
fn a_tray_shows_and_hides_its_icon_through_the_shell() {
    let (wake, _woken) = counting();
    let pixels = vec![0; 32 * 32 * 4];
    let tray = SystemTray::start(quiet(), "everything test", pixels, 32, &wake).expect("made");
    tray.set_visible(false).expect("hidden");
    assert_eq!(tray.icon.get(), Some(false));
    assert_eq!(tray.next(), None, "nothing clicked");
}

#[test]
fn an_icon_the_shell_cannot_show_is_reported() {
    let (wake, _woken) = counting();
    let busy: Shell<(), &str> = (|_builder| Ok(()), |(), _shown| Err("busy"));
    let tray = SystemTray::start(busy, "everything test", vec![0; 32 * 32 * 4], 32, &wake);
    let shown = tray.expect("made").set_visible(true);
    assert_eq!(shown, Err("could not create the tray icon: busy".to_owned()));
}
