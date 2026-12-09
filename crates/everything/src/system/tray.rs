use alloc::sync::Arc;
use core::fmt;
use std::sync::mpsc::{self, Receiver, Sender};

use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[cfg(test)]
mod tests;

pub(crate) type Wake = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TrayCommand {
    Exit,
    Show,
}

pub(crate) trait Tray {
    fn next(&self) -> Option<TrayCommand>;
    fn set_visible(&self, visible: bool) -> Result<(), String>;
}

pub(crate) struct SystemTray {
    commands: Receiver<TrayCommand>,
    icon: TrayIcon,
}

impl SystemTray {
    pub(crate) fn start(
        title: &str,
        rgba: Vec<u8>,
        side: u32,
        wake: &Wake,
    ) -> Result<Self, String> {
        let (sender, commands) = mpsc::channel();
        let show_item = MenuItem::new("Show", true, None);
        let exit_item = MenuItem::new("Exit", true, None);
        let menu = Menu::with_items(&[&show_item, &exit_item]).map_err(failed)?;
        let icon = TrayIconBuilder::new()
            .with_icon(image(rgba, side)?)
            .with_tooltip(title)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .map_err(failed)?;
        let (show, exit) = (show_item.id().clone(), exit_item.id().clone());
        let menu_events = menu_handler(show, exit, sender.clone(), Arc::clone(wake));
        let _previous = MenuEvent::set_event_handler(Some(Arc::new(menu_events)));
        TrayIconEvent::set_event_handler(Some(icon_handler(sender, Arc::clone(wake))));
        Ok(Self { commands, icon })
    }
}

impl Tray for SystemTray {
    fn next(&self) -> Option<TrayCommand> {
        self.commands.try_recv().ok()
    }

    fn set_visible(&self, visible: bool) -> Result<(), String> {
        self.icon.set_visible(visible).map_err(failed)
    }
}

fn failed<E>(error: E) -> String
where
    E: fmt::Display,
{
    format!("could not create the tray icon: {error}")
}

fn forward(sender: &Sender<TrayCommand>, wake: &Wake, command: TrayCommand) {
    let _: Option<()> = sender.send(command).ok();
    wake();
}

fn icon_handler(sender: Sender<TrayCommand>, wake: Wake) -> impl Fn(TrayIconEvent) + Send + Sync {
    move |event| {
        let left_click = matches!(
            event,
            TrayIconEvent::Click {
                id: _,
                position: _,
                rect: _,
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
            }
        );
        if left_click {
            forward(&sender, &wake, TrayCommand::Show);
        }
    }
}

fn image(rgba: Vec<u8>, side: u32) -> Result<Icon, String> {
    Icon::from_rgba(rgba, side, side).map_err(failed)
}

fn menu_handler(
    show: MenuId,
    exit: MenuId,
    sender: Sender<TrayCommand>,
    wake: Wake,
) -> impl Fn(MenuEvent) + Send + Sync {
    move |event| {
        let command = if event.id == show {
            TrayCommand::Show
        } else if event.id == exit {
            TrayCommand::Exit
        } else {
            return;
        };
        forward(&sender, &wake, command);
    }
}
