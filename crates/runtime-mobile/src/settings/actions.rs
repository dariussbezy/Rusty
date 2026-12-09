//! The runtime calls behind presses, submits and picked files. Outcomes show
//! as toasts, like Valenced's.

use std::sync::atomic::Ordering;

use phoenix_runtime::{
   Chosen,
   Control,
   PluginInfo,
   installer::Installed,
   repos,
};

use crate::settings::{
   Field,
   Job,
   LOG_QUEUED,
   Listing,
   Overlay,
   Press,
   ReloadFor,
   layout,
   settings,
};

fn plugin(index: usize) -> Option<PluginInfo> {
   settings().plugins.get(index).cloned()
}

fn toast(message: &str) {
   if let Err(err) = crate::picker::toast(message) {
      log::warn!("toast {message:?}: {err}");
   }
}

/// Asks to reload Discord, for a change that reaches every screen only then.
/// The dialog opens over the page the press came from.
fn ask_reload(reason: ReloadFor) {
   settings().overlay = Some(Overlay::ConfirmReload(reason));
}

/// Makes the runtime calls `job` asks for. They take the engine lock, so they
/// run before the settings lock is taken.
pub fn act(job: &Job) {
   match *job {
      Job::Log => LOG_QUEUED.store(false, Ordering::Relaxed),
      // The editor is multiline: Enter is a newline there, and Save saves.
      // The search bars filter as they change, so their search key does
      // nothing more.
      Job::Submit(Field::Code(_) | Field::SearchPlugins | Field::SearchBrowse)
      | Job::NavigateTo(_)
      | Job::Draft(..)
      | Job::Refresh
      | Job::ThemeChanged => {},
      Job::Submit(field) => submit(field),
      Job::Picked(ref picked) => {
         match picked {
            Ok(Some((file, bytes))) => {
               installed(phoenix_runtime::install_file(file, bytes.clone()), file);
            },
            Ok(None) => {},
            Err(err) => {
               log::error!("file picker: {err}");
               toast(&format!("The file picker failed: {err}"));
            },
         }
      },
      Job::Press(pressed) => press(pressed),
   }
}

fn submit(field: Field) {
   let Some(draft) = settings().drafts.remove(&field) else {
      return;
   };
   let input = draft.trim();
   match field {
      Field::Eval if !input.is_empty() => phoenix_runtime::evaluate(input),
      Field::Install if !input.is_empty() => {
         installed(phoenix_runtime::install(input), input);
      },
      Field::IconPack if !input.is_empty() => {
         match crate::theming::add_icon_pack(input) {
            Ok(name) => toast(&format!("Added {name}")),
            Err(err) => {
               toast(&format!("Couldn't add the icon pack: {err}"));
               settings().drafts.insert(field, draft);
            },
         }
      },
      Field::AddRepo if !input.is_empty() => {
         match repos::add(input) {
            Ok(url) => toast(&format!("Added {}", repos::label(&url))),
            Err(err) => {
               toast(&format!("Couldn't add the repository: {err}"));
               // Keep what was typed, to fix it.
               settings().drafts.insert(field, draft);
            },
         }
      },
      Field::Setting(index, at) => {
         let Some(plugin) = plugin(index) else {
            return;
         };
         let Some(setting) = plugin.settings.get(at) else {
            return;
         };
         let value = match setting.control {
            Control::Text(_) | Control::Secret(_) => Chosen::Text(draft.clone()),
            Control::Number(_) => {
               let Ok(number) = input.parse::<f64>() else {
                  log::error!(
                     "[{}] {}: {input:?} is not a number",
                     plugin.name,
                     setting.key
                  );
                  return;
               };
               Chosen::Number(number)
            },
            Control::Switch(_)
            | Control::Select { .. }
            | Control::Multi { .. }
            | Control::Button
            | Control::Notice { .. } => return,
         };
         phoenix_runtime::set_setting(&plugin.name, &setting.key, value);
      },
      Field::Eval
      | Field::Install
      | Field::AddRepo
      | Field::SearchPlugins
      | Field::SearchBrowse
      | Field::IconPack
      | Field::Code(_) => {},
   }
}

fn press(pressed: Press) {
   match pressed {
      Press::PickFile => crate::picker::pick(),
      // The editor starts from the plugin's code, kept as the field's draft.
      Press::EditCode(index) => {
         if let Some(plugin) = plugin(index)
            && let Some(source) = phoenix_runtime::source(&plugin.name)
         {
            settings().drafts.insert(Field::Code(index), source);
         }
      },
      Press::SaveCode(index) => {
         let draft = settings().drafts.get(&Field::Code(index)).cloned();
         if let (Some(plugin), Some(source)) = (plugin(index), draft) {
            match phoenix_runtime::save_source(&plugin.name, source) {
               Ok(()) => log::info!("saved {} and restarted it", plugin.name),
               Err(err) => {
                  log::error!("saving {} failed: {err}", plugin.name);
                  toast(&err.to_string());
               },
            }
         }
      },
      Press::Toggle(index) => {
         if let Some(plugin) = plugin(index) {
            phoenix_runtime::set_enabled(&plugin.name, !plugin.state.is_on());
         }
      },
      Press::Reload(index) => {
         if let Some(plugin) = plugin(index) {
            phoenix_runtime::reload(&plugin.name);
         }
      },
      Press::ReloadAll => {
         phoenix_runtime::reload_all();
         toast("Reloaded every plugin");
      },
      Press::Setting(index, at) => {
         let Some(plugin) = plugin(index) else {
            return;
         };
         match plugin
            .settings
            .get(at)
            .map(|setting| (&setting.key, &setting.control))
         {
            Some((key, Control::Switch(on))) => {
               phoenix_runtime::set_setting(&plugin.name, key, Chosen::Switch(!on));
            },
            Some((key, Control::Button)) => phoenix_runtime::press(&plugin.name, key),
            _ => {},
         }
      },
      Press::Choose(index, at, option) => {
         if let Some(plugin) = plugin(index)
            && let Some(setting) = plugin.settings.get(at)
            && let Some(value) = setting.control.pick(option)
         {
            phoenix_runtime::set_setting(&plugin.name, &setting.key, value);
         }
      },
      // A second tap lands after the first closed the dialog: running the
      // install again over the one in flight froze Discord.
      Press::Confirm(overlay) if settings().overlay == Some(overlay) => confirm(overlay),
      Press::Confirm(_) => {},
      Press::AddRepo => submit(Field::AddRepo),
      Press::RestoreRepo => restore_repo(),
      Press::RefreshRepos => {
         repos::fetch_all(true);
         toast("Refreshing repositories");
      },
      Press::MoveRepo(index, up) => {
         if let Some(repo) = repos::list().into_iter().nth(index)
            && let Err(err) = repos::move_by(&repo.url, up)
         {
            toast(&format!("Couldn't move {}: {err}", repo.label()));
         }
      },
      Press::RefreshRepo(index) => {
         if let Some(repo) = repos::list().into_iter().nth(index) {
            repos::refresh(&repo.url);
            toast(&format!("Refreshing {}", repo.label()));
         }
      },
      Press::CopyRepoUrl(index) => {
         if let Some(repo) = repos::list().into_iter().nth(index) {
            match crate::picker::copy(&repo.url) {
               Ok(()) => toast("Copied to clipboard"),
               Err(err) => toast(&format!("Couldn't copy: {err}")),
            }
         }
      },
      Press::OpenAuthor(of, person, contact) => {
         let plugins = settings().plugins.clone();
         let people = layout::people_of(of, &plugins);
         let contact = usize::from(contact);
         let url = people.get(usize::from(person)).and_then(|person| {
            match person.discord.get(contact) {
               Some(id) => Some(format!("https://discord.com/users/{id}")),
               // Past the profiles: `contact` counts them first.
               None => {
                  person
                     .links
                     .get(contact - person.discord.len())
                     .map(|(url, _)| url.clone())
               },
            }
         });
         if let Some(url) = url
            && let Err(err) = crate::picker::open(&url)
         {
            toast(&format!("Couldn't open it: {err}"));
         }
      },
      Press::ToggleRepo(index) => {
         if let Some(repo) = repos::list().into_iter().nth(index)
            && let Err(err) = repos::set_enabled(&repo.url, !repos::enabled(&repo.url))
         {
            toast(&format!("Couldn't change {}: {err}", repo.label()));
         }
      },
      Press::ToggleHeld(index) => {
         if let Some(plugin) = plugin(index)
            && let Err(err) = repos::set_held(&plugin.name, !repos::held(&plugin.name))
         {
            toast(&format!("Couldn't change updates of {}: {err}", plugin.name));
         }
      },
      Press::ToggleAutoUpdate => {
         if let Err(err) =
            phoenix_runtime::update::set_auto_update(!phoenix_runtime::update::auto_update())
         {
            toast(&format!("Couldn't change automatic updates: {err}"));
         }
      },
      Press::CopyId(index) => {
         if let Some(plugin) = plugin(index) {
            let text = plugin
               .state
               .error()
               .map_or_else(|| plugin.name.clone(), str::to_owned);
            match crate::picker::copy(&text) {
               Ok(()) => toast("Copied to clipboard"),
               Err(err) => toast(&format!("Couldn't copy: {err}")),
            }
         }
      },
      Press::EnterRecovery => {
         match phoenix_runtime::request_recovery() {
            Ok(()) => {
               toast("Recovery Mode starts the next time Discord opens. Close and reopen it.");
            },
            Err(err) => toast(&format!("Couldn't enter Recovery Mode: {err}")),
         }
      },
      Press::ToggleCapture => crate::capture::set_enabled(!crate::capture::enabled()),
      Press::PickPluginIcons(index) => {
         let key = crate::theming::plugin_icon_packs()
            .into_iter()
            .nth(usize::from(index))
            .map(|(key, _)| key);
         if key.is_some() && crate::theming::plugin_pack() != key {
            crate::theming::set_plugin_pack(key);
            ask_reload(ReloadFor::Icons);
         }
      },
      Press::PickColors(index) => {
         if let Some(theme) = crate::theming::all_colors().get(index).copied() {
            let changed = crate::theming::colors().id != theme.id;
            crate::theming::set_colors(theme.id);
            if changed {
               ask_reload(ReloadFor::Colors);
            }
         }
      },
      Press::PickIconPack(index) => {
         let changed = crate::theming::icon_pack() != index || crate::theming::plugin_pack().is_some();
         crate::theming::set_icon_pack(index);
         if changed {
            ask_reload(ReloadFor::Icons);
         }
      },
      Press::RemoveIconPack(index) => {
         let active = crate::theming::icon_pack() == Some(index);
         crate::theming::remove_icon_pack(index);
         if active {
            ask_reload(ReloadFor::Icons);
         }
      },
      Press::AddIconPack => submit(Field::IconPack),
      Press::ResetThemes => {
         crate::theming::reset();
         ask_reload(ReloadFor::Theming);
      },
      Press::ToggleTheming => {
         crate::theming::set_disabled(!crate::theming::disabled());
         ask_reload(ReloadFor::Theming);
      },
      Press::EmojiPacks => toast("Emoji packs aren't supported on Phoenix yet"),
      Press::PickFont(face) => pick_font(face),
      Press::ImportFont => import_font(),
      Press::CopyCaptures => {
         match crate::capture::next_part() {
            None => toast("Nothing captured yet"),
            Some((part, parts, captures)) => {
               match crate::picker::copy(&captures) {
                  Ok(()) if parts == 1 => toast("Copied the captures"),
                  Ok(()) => {
                     toast(&format!(
                        "Copied part {part} of {parts}. Press again for the next"
                     ));
                  },
                  Err(err) => toast(&format!("Couldn't copy: {err}")),
               }
            },
         }
      },
      Press::ClearCaptures => {
         crate::capture::clear();
         toast("Cleared the captures");
      },
      Press::CheckUpdates => check_updates(),
      Press::ApplyUpdate => {
         phoenix_runtime::update::apply();
      },
      Press::OpenSite => {
         if let Err(err) = crate::picker::open(phoenix_runtime::update::SITE) {
            log::error!("opening {}: {err}", phoenix_runtime::update::SITE);
         }
      },
      Press::ToggleStaff => {
         phoenix_runtime::set_staff_enabled(!phoenix_runtime::staff_enabled());
      },
      Press::ToggleRemoteShell => {
         phoenix_runtime::set_remote_shell_enabled(!phoenix_runtime::remote_shell_enabled());
      },
      Press::ToggleChannel => toggle_channel(),
      Press::OpenInstall => {
         phoenix_runtime::update::fetch_catalog();
         repos::fetch_all(false);
      },
      Press::OpenAdvanced => repos::fetch_all(false),
      Press::StartDiscordUpdate => {
         #[cfg(target_os = "android")]
         crate::discord_update::start();
      },
      Press::OpenMain
      | Press::OpenThemes
      | Press::OpenThemeColors
      | Press::OpenThemeIcons
      | Press::OpenThemePlugins
      | Press::OpenThemeFonts
      | Press::OpenPlugins
      | Press::OpenConsole
      | Press::OpenPlugin(_)
      | Press::OpenDiscordUpdate
      | Press::Show(_)
      | Press::CloseOverlay
      | Press::ToggleFilter(_)
      | Press::ToggleMatchAll
      | Press::Sort(_)
      | Press::ToggleReverse(_)
      | Press::ToggleRepoFilter(_)
      | Press::Measure
      | Press::Back => {},
   }
}

/// Asks whether to install `listing` anyway when the scanner blocked it.
fn blocked(result: &Result<Installed, phoenix_runtime::Error>, listing: Listing) -> bool {
   let Err(phoenix_runtime::Error::Unsafe { why, .. }) = result else {
      return false;
   };
   log::warn!("the plugin scanner blocked an install: it {why}");
   why.clone_into(&mut super::BLOCKED.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
   settings().overlay = Some(Overlay::ConfirmUnsafe(listing));
   true
}

/// What the open dialog's confirm button does.
fn confirm(overlay: Overlay) {
   match overlay {
      Overlay::ConfirmInstall(listing) => {
         let Some((item, _)) = layout::listing(listing) else {
            toast("That plugin is no longer listed");
            return;
         };
         let result = phoenix_runtime::update::install_item(&item);
         if blocked(&result, listing) {
            return;
         }
         if let Ok(done) = &result {
            settings().browse_kept.push(done.name.clone());
         }
         installed(result, &layout::display_name(&item.name));
      },
      Overlay::ConfirmUnsafe(listing) => {
         let Some((item, _)) = layout::listing(listing) else {
            toast("That plugin is no longer listed");
            return;
         };
         phoenix_runtime::scan::allow_once(&item.name);
         let result = phoenix_runtime::update::install_item(&item);
         if let Ok(done) = &result {
            settings().browse_kept.push(done.name.clone());
         }
         installed(result, &layout::display_name(&item.name));
      },
      Overlay::ConfirmVersion(listing, at) => {
         let Some((item, _)) = layout::listing(listing) else {
            toast("That plugin is no longer listed");
            return;
         };
         let Some((version, _)) = item.versions.get(usize::from(at)).cloned() else {
            toast("That version is no longer listed");
            return;
         };
         let result = phoenix_runtime::update::install_version(&item, &version);
         if blocked(&result, listing) {
            return;
         }
         if let Ok(done) = &result {
            settings().browse_kept.push(done.name.clone());
         }
         installed(result, &format!("{} {version}", layout::display_name(&item.name)));
      },
      Overlay::ConfirmUninstall(index) => {
         if let Some(plugin) = plugin(index) {
            let name = layout::display_name(&plugin.name);
            match phoenix_runtime::uninstall(&plugin.name) {
               Ok(phoenix_runtime::Uninstalled::Removed) => toast(&format!("Uninstalled {name}")),
               Ok(phoenix_runtime::Uninstalled::RestoredBundled) => {
                  toast(&format!("Restored the built-in {name}"));
               },
               Err(err) => toast(&format!("Couldn't uninstall {name}: {err}")),
            }
         }
      },
      Overlay::ConfirmClearData(index) => {
         if let Some(plugin) = plugin(index) {
            let name = layout::display_name(&plugin.name);
            match phoenix_runtime::clear_data(&plugin.name) {
               Ok(()) => toast(&format!("Cleared the data of {name}")),
               Err(err) => toast(&format!("Couldn't clear the data of {name}: {err}")),
            }
         }
      },
      Overlay::ConfirmRemoveRepo(index) => {
         if let Some(repo) = repos::list().into_iter().nth(index) {
            match repos::remove(&repo.url) {
               Ok(()) => toast(&format!("Removed {}", repo.label())),
               Err(err) => toast(&format!("Couldn't remove {}: {err}", repo.label())),
            }
         }
      },
      Overlay::ConfirmReload(_) => {
         if let Err(err) = crate::relaunch() {
            toast(&format!("Couldn't reload Discord: {err}"));
         }
      },
      Overlay::PluginOptions(_)
      | Overlay::ListingDetails(_)
      | Overlay::Filters(_)
      | Overlay::RepoOptions(_)
      | Overlay::Updates
      | Overlay::Authors(_) => {},
   }
}

/// Saves the other update channel and asks it for updates, which offer its
/// loader even when it is older than this one.
fn toggle_channel() {
   use phoenix_runtime::update::{
      self,
      Channel,
   };
   let next = match update::channel() {
      Channel::Stable => Channel::Prerelease,
      Channel::Prerelease => Channel::Stable,
   };
   match update::select_channel(next) {
      Ok(()) => update::check_now(),
      Err(err) => {
         log::error!("switching to {}: {err}", next.name());
         toast(&format!("Couldn't switch channels: {err}"));
      },
   }
}

/// Rusty's and its plugins' updates, and on Android Discord's.
fn check_updates() {
   phoenix_runtime::update::check_now();
   #[cfg(target_os = "android")]
   std::thread::spawn(crate::discord_update::check);
}

#[cfg(target_os = "android")]
fn pick_font(face: u8) {
   crate::theming::set_font(face);
   let face = match face {
      0 => {
         ask_reload(ReloadFor::Font);
         return;
      },
      1 => crate::fonts::Face::System,
      _ => crate::fonts::Face::Imported,
   };
   match crate::fonts::apply("rusty", face) {
      Ok(()) => ask_reload(ReloadFor::Font),
      Err(err) => toast(&format!("Couldn't set the font: {err}")),
   }
}

/// iOS swaps gg sans when Discord starts, so a new font shows after a
/// reload; the font is checked now so a broken one is caught here.
#[cfg(target_os = "ios")]
fn pick_font(face: u8) {
   if face == 2 && let Err(err) = crate::ios_fonts::apply("rusty", crate::ios_fonts::Face::Imported) {
      toast(&format!("Couldn't set the font: {err}"));
      return;
   }
   crate::theming::set_font(face);
   ask_reload(ReloadFor::Font);
}

#[cfg(target_os = "android")]
fn import_font() {
   match crate::fonts::import("rusty") {
      Ok(true) => pick_font(2),
      Ok(false) => {},
      Err(err) => toast(&format!("Couldn't import the font: {err}")),
   }
}

#[cfg(target_os = "ios")]
fn import_font() {
   match crate::ios_fonts::import("rusty") {
      Ok(true) => pick_font(2),
      Ok(false) => {},
      Err(err) => toast(&format!("Couldn't import the font: {err}")),
   }
}

/// Adds Sunbird Plugins back, which every install starts with.
fn restore_repo() {
   let sunbird = repos::SUNBIRD_PLUGINS;
   if repos::list().iter().any(|repo| repo.url == sunbird) {
      toast("Sunbird Plugins is already added");
      return;
   }
   match repos::add(sunbird) {
      Ok(_) => toast("Added Sunbird Plugins back"),
      Err(err) => toast(&format!("Couldn't add Sunbird Plugins: {err}")),
   }
}

/// Toasts an install's outcome.
fn installed(result: Result<Installed, phoenix_runtime::Error>, from: &str) {
   match result {
      Ok(installed) if !installed.cautions.is_empty() => {
         log::warn!("{installed} from {from}; the scanner notes it {:?}", installed.cautions);
         toast(&format!("{installed}. Scanner: it {}", installed.cautions.join("; ")));
      },
      Ok(installed) => {
         log::info!("{installed} from {from}");
         toast(&format!("{installed}"));
      },
      Err(err) => {
         log::error!("install failed: {err}");
         toast(&format!("Couldn't install {from}: {err}"));
      },
   }
}
