//! Home runs its effects immediately so later controls in the same
//! egui pass see the result, including the newly selected language.
use super::*;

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
    pub(super) fn send(&mut self, msg: HomeMsg) -> Option<Navigate> {
        let mut theme_error = None;
        for effect in home_update(&mut self.model, msg) {
            match effect {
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
