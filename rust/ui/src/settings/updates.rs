//! Manual and daily Store checks share the application's update reminder.
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use hotcpu_core::update::{self, Found, PackageUpdate};
use windows::Services::Store::{StoreContext, StorePackageUpdateState as State};
use windows::Win32::UI::Shell::IInitializeWithWindow;
use windows::core::{Interface, Result};
use windows_collections::IIterable;

use super::{Builder, RIGHT_EDGE, Shell};
use crate::canvas::Rect;
use crate::controls::{Control, FONT, Page, Role, Tone};

pub(super) struct Updates {
    pub daily: Rc<Control>,
    pub check: Rc<Control>,
    status: Rc<Control>,
    store: Rc<Control>,
    package: RefCell<Option<PackageUpdate>>,
    pending: RefCell<Option<Receiver<Result<State>>>>,
}

impl Updates {
    pub fn build(builder: &Builder, page: &Rc<Page>) -> Result<Self> {
        let text = |key| builder.look.text(key);
        let x = 20.0;
        page.heading(&format!("HotCPU v{}", builder.shell.options.version), x, 20.0)?;
        page.line("Microsoft Store", FONT, Tone::Dim, x, 46.0)?;
        let daily = page.check(text("SettingsForm_General_CheckForUpdates"), x, 88.0)?;
        let check = page.button(text("Update_CheckNow"), Role::Main, x, 130.0, 170.0)?;
        let status = page.paragraph("", FONT, Tone::Normal, Rect::new(x, 178.0, RIGHT_EDGE - x, 90.0))?;
        let width = builder.width(text("Update_OpenStore")).max(builder.width(text("Update_Button"))) + 24.0;
        let store = page.button(text("Update_OpenStore"), Role::Normal, x, 278.0, width.max(170.0))?;
        builder.on_change(&store, |shell, parts| parts.updates.install(shell));
        builder.on_change(&check, |shell, parts| {
            let updates = &parts.updates;
            updates.package.take();
            updates.check.set_enabled(false);
            updates.status.set_text(shell.look.text("Update_Checking"));
            updates.store.set_text(shell.look.text("Update_OpenStore"));
            shell.host.check_for_updates();
        });
        Ok(Self { daily, check, status, store, package: RefCell::default(), pending: RefCell::default() })
    }

    // Request the interactive Store prompt on the UI thread, then wait off-thread.
    fn request(shell: &Shell, package: PackageUpdate) -> Result<Receiver<Result<State>>> {
        let context = StoreContext::GetDefault()?;
        // The settings window is alive for this click.
        unsafe { context.cast::<IInitializeWithWindow>()?.Initialize(shell.window.get())? };
        let items = IIterable::<PackageUpdate>::from(vec![Some(package)]);
        let operation = context.RequestDownloadAndInstallStorePackageUpdatesAsync(&items)?;
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = send.send(operation.join().and_then(|result| result.OverallState()));
        });
        Ok(receive)
    }

    fn install(&self, shell: &Shell) {
        let Some(package) = self.package.take() else {
            return shell.host.open(update::PRODUCT_PAGE);
        };
        self.check.set_enabled(false);
        self.store.set_enabled(false);
        self.status.set_text(&format!("Microsoft Store · {}…", shell.look.text("Update_Button")));
        match Self::request(shell, package.clone()) {
            Ok(receiver) => {
                self.package.replace(Some(package));
                self.pending.replace(Some(receiver));
            }
            Err(_) => self.show_result(shell, Found::NoAnswer, None),
        }
    }

    pub fn poll(&self, shell: &Shell) {
        let result = self.pending.borrow().as_ref().map(Receiver::try_recv);
        let outcome = match result {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(Ok(Ok(state))) => Some(state),
            _ => None,
        };
        self.pending.take();
        let package = self.package.take();
        match outcome {
            Some(State::Completed) => {
                self.show_result(shell, Found::None, None);
                self.status.set_text("Microsoft Store ✓");
            }
            Some(State::Canceled) => self.show_result(shell, Found::Update, package),
            _ => self.show_result(shell, Found::NoAnswer, None),
        }
    }

    pub fn show_result(&self, shell: &Shell, found: Found, package: Option<PackageUpdate>) {
        self.package.replace(package);
        self.store.set_enabled(true);
        let (message, action) = labels(found);
        self.status.set_text(&shell.look.texts.format(message, &[&shell.options.version]));
        self.store.set_text(shell.look.text(action));
        self.check.set_enabled(true);
    }
}

fn labels(found: Found) -> (&'static str, &'static str) {
    match found {
        Found::Update => ("Update_Text", "Update_Button"),
        Found::None => ("Update_None", "Update_OpenStore"),
        Found::NoAnswer => ("Update_NoAnswer", "Update_OpenStore"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_confirmed_update_offers_installation() {
        assert_eq!(labels(Found::Update), ("Update_Text", "Update_Button"));
        assert_eq!(labels(Found::None), ("Update_None", "Update_OpenStore"));
        assert_eq!(labels(Found::NoAnswer), ("Update_NoAnswer", "Update_OpenStore"));
    }
}
