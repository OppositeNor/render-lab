//! Home applies local changes immediately. External process results arrive between frames.
use super::*;

/// A worker reports one result. A failed spawn or a disconnected worker reports failure.
pub(super) struct Task(std::sync::mpsc::Receiver<bool>);

impl Task {
    fn start(work: impl FnOnce() -> bool + Send + 'static) -> Self {
        let (send, recv) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new().spawn(move || {
            let _ = send.send(work());
        });
        Self(recv)
    }

    fn poll(&self) -> Option<bool> {
        use std::sync::mpsc::TryRecvError;
        match self.0.try_recv() {
            Ok(ok) => Some(ok),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(false),
        }
    }
}

impl Navigate {
    pub(super) fn user(choice: Choice) -> Self {
        Self {
            source: Source::User,
            choice,
            demo: None,
        }
    }
}

impl Home {
    pub(super) fn poll_python(&mut self) {
        if let Some(available) = self.python_probe.as_ref().and_then(Task::poll) {
            self.python_probe = None;
            self.send(HomeMsg::PythonAvailable(available));
        }
    }

    /// Offscreen snapshots have no next redraw on which to collect the result.
    pub(super) fn wait_for_python(&mut self) {
        if let Some(task) = self.python_probe.take() {
            self.send(HomeMsg::PythonAvailable(task.0.recv().unwrap_or(false)));
        }
    }

    pub(super) fn poll_clipboard(&mut self) {
        if let Some(copied) = self.clipboard_transfer.as_ref().and_then(Task::poll) {
            self.clipboard_transfer = None;
            let message = if copied {
                tr("packages-copy_ok")
            } else {
                tr("packages-copy_error")
            };
            self.view
                .popups
                .push(Popup::new(tr("packages-integrations"), message).closing_after(4.0));
        }
        if self.clipboard_transfer.is_none()
            && let Some(text) = self.view.clipboard.take()
        {
            self.clipboard_transfer =
                Some(Task::start(move || crate::platform::clipboard::copy(&text)));
        }
    }

    pub(super) fn send(&mut self, msg: HomeMsg) -> Option<Navigate> {
        let mut theme_error = None;
        for effect in home_update(&mut self.model, msg) {
            match effect {
                HomeEffect::CheckPython => {
                    if self.python_probe.is_none()
                        && resources::packages().iter().any(|p| !p.tools.is_empty())
                    {
                        self.python_probe =
                            Some(Task::start(|| crate::platform::python::system().is_some()));
                    }
                }
                HomeEffect::ListThemes => {
                    let (themes, errors) = theme::list();
                    self.send(HomeMsg::Themes(themes, errors));
                }
                HomeEffect::Interface(changed_theme) => {
                    let config = self.model.applied();
                    i18n::set(config.language);
                    crate::pseudocode::set_style(config.listing_style);
                    if changed_theme {
                        theme_error = theme::apply(&config.theme).err();
                    }
                }
                HomeEffect::Save(config) => {
                    let result = match &self.model.settings().path {
                        Some(path) => match config.save(path) {
                            Ok(()) => HomeMsg::Saved(
                                config,
                                format!("{} {}", tr("home-saved_to"), path.display()),
                            ),
                            Err(e) => HomeMsg::Message(format!(
                                "{} {e:#}",
                                tr("home-applied_but_not_saved")
                            )),
                        },
                        None => HomeMsg::Saved(config, tr("home-applied_for_session").into()),
                    };
                    self.send(result);
                }
                HomeEffect::WriteNarration => {
                    let settings = self.model.settings();
                    if let Some(path) = &settings.path
                        && let Err(e) = settings.saved.save(path)
                    {
                        self.send(HomeMsg::Message(format!(
                            "{} {e:#}",
                            tr("home-applied_but_not_saved")
                        )));
                    }
                }
                HomeEffect::Restored => {
                    self.send(HomeMsg::Message(
                        tr("home-restored_the_previous_settings").into(),
                    ));
                }
                HomeEffect::ConfirmInstall => {
                    if let Some(worker) = self.worker.as_mut() {
                        worker.download.start();
                    }
                }
                HomeEffect::CopyIntegration(text) => self.view.clipboard = Some(text),
                HomeEffect::Click => self.view.clicked = true,
                HomeEffect::Music(volume) => self.view.music = Some(volume),
                HomeEffect::Navigate(to) => return Some(to),
            }
        }
        if let Some(e) = theme_error {
            // A theme that failed to load takes precedence over the save confirmation.
            self.send(HomeMsg::Message(format!("{e:#}")));
        }
        None
    }
}
