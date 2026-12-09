//! A "Rusty" row in Discord's Settings that opens phoenix's own
//! pages.
//!
//! Phoenix builds its UI as a stream of UI-op batches from Rust to Java. This
//! module rewrites those batches to splice in nodes built from Phoenix's own
//! layouts, and answers view events on them. Injected nodes use ids from
//! `0x5000_0000`, far above the counter Rust allocates from.

mod actions;
mod batch;
mod cards;
mod code;
mod console;
mod layout;
mod pages;
mod plugin;
mod render;
mod rows;
pub mod theme;
mod tree;
#[cfg(target_os = "android")] mod updater;

use std::{
   collections::{
      HashMap,
      HashSet,
   },
   sync::{
      LazyLock,
      Mutex,
      MutexGuard,
      OnceLock,
      PoisonError,
      atomic::{
         AtomicBool,
         Ordering,
      },
      mpsc::{
         self,
         Sender,
      },
   },
   thread,
};

use phoenix_runtime::PluginInfo;
use phoenix_ui_mobile::{
   Op,
   Props,
   encode,
};

use crate::{
   bridge::{
      self,
      Action,
      Sink,
   },
   settings::{
      actions::act,
      batch::{
         filter_dispatch,
         rewrite_ops,
      },
      tree::{
         SlotPool,
         Tree,
      },
   },
};

const FIRST_ID: i32 = 0x5000_0000;
/// The host drops motion slots at or above 65536, and Rust counts its own up
/// from 0, so phoenix takes them downward from the top.
const SLOT_END: i32 = 1 << 16;
/// The Settings row and the page it opens.
const TITLE: &str = "Rusty";
// Icons Phoenix draws on both platforms: iOS resolves `res://` names through
// PhoenixFatClient's `rn_shared_images.txt`, which lacks most `ic_mana_*`
// variants Android ships.
const ICON_PLUGIN: &str = "res://ic_mana_puzzle_piece";
const ICON_CHECK: &str = "res://ic_mana_checkmark_large";
const ICON_RELOAD: &str = "res://ic_mana_refresh";
const ICON_CONSOLE: &str = "res://ic_mana_slash_box";
const ICON_FILE: &str = "res://ic_mana_file_up";

/// A plugin listing on Browse: Rusty's catalog by index, or a repository's
/// plugin by the repository's and its own index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Listing {
   Catalog(usize),
   Repo(usize, usize),
}

/// Whose authors a sheet lists: a Browse listing's, or an installed plugin's
/// by index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AuthorsOf {
   Listing(Listing),
   Plugin(usize),
}

/// The Plugins page's filters, like Valenced's Filter & Sort sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PluginFilter {
   Enabled,
   Disabled,
   Errors,
   PendingUpdate,
   Configurable,
   Internal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PluginSort {
   Name,
   EnabledFirst,
}

/// Which page a Filter & Sort sheet belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FilterPage {
   Plugins,
   Browse,
}

/// A sheet or dialog over the top page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Overlay {
   /// Valenced's plugin options sheet, by plugin index.
   PluginOptions(usize),
   /// A listing's details on Browse, Valenced's install options sheet.
   ListingDetails(Listing),
   Filters(FilterPage),
   ConfirmInstall(Listing),
   ConfirmUninstall(usize),
   ConfirmClearData(usize),
   ConfirmRemoveRepo(usize),
   /// Valenced's repository menu: move, refresh, copy, remove.
   RepoOptions(usize),
   /// The updates the last check found, and Update all.
   Updates,
   /// Asks to reload Discord for a change that applies everywhere only then.
   ConfirmReload(ReloadFor),
   /// Valenced's contributor sheet: each person's Discord profiles and links.
   Authors(AuthorsOf),
   /// Installs one version of a listing, by its place in
   /// [`phoenix_runtime::update::Listed::versions`].
   ConfirmVersion(Listing, u16),
   /// The plugin scanner blocked a listing; installing it anyway is the
   /// user's call. What it found is in [`BLOCKED`].
   ConfirmUnsafe(Listing),
}

/// What the plugin scanner found in the install it last blocked.
static BLOCKED: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// What a reload would apply, for the dialog's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReloadFor {
   Colors,
   Icons,
   Font,
   Theming,
   Plugins,
}

/// Plugins are named by their index in [`phoenix_runtime::plugins`] as of the
/// last render, which every install follows with a fresh one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Press {
   /// Opens a person's contact on an authors sheet: their Discord profiles
   /// first, then their links.
   OpenAuthor(AuthorsOf, u8, u8),
   /// The Rusty page, Valenced's main page.
   OpenMain,
   OpenPlugins,
   /// Repositories and updates.
   OpenAdvanced,
   /// Adds the repository typed into [`Field::AddRepo`].
   AddRepo,
   /// Adds Sunbird Plugins back after the user removed it.
   RestoreRepo,
   OpenConsole,
   /// Browse Plugins.
   OpenInstall,
   /// A plugin's settings page.
   OpenPlugin(usize),
   /// A plugin's code page, and saving what it holds.
   EditCode(usize),
   SaveCode(usize),
   PickFile,
   /// Opens a sheet or dialog, and closes the open one.
   Show(Overlay),
   CloseOverlay,
   /// The confirmed action of the open dialog.
   Confirm(Overlay),
   /// Fetches every repository's index again.
   RefreshRepos,
   /// A repository's menu entries, by its index in
   /// [`phoenix_runtime::repos::list`].
   MoveRepo(usize, bool),
   RefreshRepo(usize),
   CopyRepoUrl(usize),
   /// Turns a repository on or off, by its index in
   /// [`phoenix_runtime::repos::list`].
   ToggleRepo(usize),
   /// Lets a plugin update, or keeps it at its version.
   ToggleHeld(usize),
   ToggleAutoUpdate,
   ToggleFilter(PluginFilter),
   ToggleMatchAll,
   Sort(PluginSort),
   ToggleReverse(FilterPage),
   /// Shows or hides a repository's plugins on Browse.
   ToggleRepoFilter(usize),
   /// Copies a plugin's ID.
   CopyId(usize),
   EnterRecovery,
   ReloadAll,
   /// Records Discord's own toasts, dialogs and sheets (`crate::capture`).
   ToggleCapture,
   OpenThemes,
   OpenThemeColors,
   OpenThemeIcons,
   OpenThemePlugins,
   /// Picks a theme plugin's icon pack, by its place in
   /// `theming::plugin_icon_packs`.
   PickPluginIcons(u16),
   OpenThemeFonts,
   /// A color theme, by its index in `crate::theming::COLOR_THEMES`.
   PickColors(usize),
   /// An icon pack by its index, or Discord's icons.
   PickIconPack(Option<usize>),
   RemoveIconPack(usize),
   /// Adds the icon pack typed into [`Field::IconPack`].
   AddIconPack,
   /// Android's UI font: 0 Discord's, 1 the system's, 2 the imported one.
   PickFont(u8),
   ImportFont,
   ResetThemes,
   ToggleTheming,
   /// Emoji packs, which Phoenix cannot draw yet.
   EmojiPacks,
   CopyCaptures,
   ClearCaptures,
   Toggle(usize),
   Reload(usize),
   /// A plugin's switch or button, by its index in [`PluginInfo::settings`].
   Setting(usize, usize),
   /// Option `option` of a plugin's select setting.
   Choose(usize, usize, usize),
   /// Asks the site for Rusty and plugin updates, and on Android for a
   /// newer Discord.
   CheckUpdates,
   /// Apply the pending update in-app (OTA plugins / APK self-updater).
   ApplyUpdate,
   /// The site, to get the update [`crate::update`] found.
   OpenSite,
   /// The page that updates Discord itself, and starting that update.
   #[cfg_attr(not(target_os = "android"), expect(dead_code, reason = "only Android's Discord updater uses it"))]
   OpenDiscordUpdate,
   #[cfg_attr(not(target_os = "android"), expect(dead_code, reason = "only Android's Discord updater uses it"))]
   StartDiscordUpdate,
   /// A progress bar's track, which reports its width for its fill's spring.
   Measure,
   ToggleStaff,
   ToggleRemoteShell,
   /// Switches between the stable and prerelease update channels.
   ToggleChannel,
   Back,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PageKind {
   Main,
   Themes,
   ThemeColors,
   ThemeIcons,
   ThemeFonts,
   /// Valenced's Manage theme plugins: the plugins that add themes, which
   /// the Plugins page leaves out.
   ThemePlugins,
   Plugins,
   Advanced,
   Console,
   Install,
   Plugin(usize),
   Code(usize),
   DiscordUpdate,
}

/// What the UI thread hands to the worker. UI ops must not be sent from the
/// main thread, where Rust may hold the UI lock while it waits on Java.
enum Job {
   Press(Press),
   NavigateTo(usize),
   /// A text field's contents after an edit.
   Draft(Field, String),
   Submit(Field),
   Log,
   /// The file picker's answer.
   Picked(crate::picker::Picked),
   /// Something the open pages show changed.
   Refresh,
   /// Phoenix redrawn Settings for another light/dark theme.
   ThemeChanged,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Field {
   Eval,
   /// A plugin's link, installed on submit.
   Install,
   /// A plugin repository's address, added on submit.
   AddRepo,
   /// The Plugins and Browse pages' search bars, filtering as they change.
   SearchPlugins,
   SearchBrowse,
   /// An icon pack's address, added on submit.
   IconPack,
   /// A text or number setting, indexed like [`Press::Setting`].
   Setting(usize, usize),
   /// A plugin's code, by its index in [`phoenix_runtime::plugins`].
   Code(usize),
}

/// The Plugins and Browse pages' Filter & Sort choices.
struct Filters {
   plugins:      Vec<PluginFilter>,
   match_all:    bool,
   sort:         PluginSort,
   reverse:      bool,
   /// Repositories whose plugins Browse hides, by index URL.
   hidden_repos: Vec<String>,
   browse_reverse: bool,
}

/// Nodes updated in place, so typing is not interrupted.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
   Input(Field),
   Log,
}

/// The "Rusty" section in the Settings list.
struct Entry {
   root: i32,
   ids:  Vec<i32>,
   /// The built section, patched in place when its values change.
   tree: Option<tree::Tree>,
}

struct Page {
   root:     i32,
   ids:      Vec<i32>,
   kind:     PageKind,
   content:  i32,
   sections: Vec<i32>,
   slots:    Vec<(i32, Slot)>,
   /// The built sections, to update in place when a rerender keeps their shape.
   trees:    Vec<Tree>,
}

/// The open Settings screen and what phoenix added to it.
struct Screen {
   list:      i32,
   rows:      Option<Rows>,
   navigator: Option<Navigator>,
   header:    Option<Props>,
   stack:     Vec<Page>,
}

/// Rust's own rows in the list and pages on the navigator, kept current
/// from its batches.
struct Rows {
   rust:   Vec<i32>,
   search: Option<i32>,
   entry:  Entry,
}

struct Navigator {
   id:         i32,
   rust_pages: Option<Vec<i32>>,
}

impl Screen {
   fn navigator_id(&self) -> Option<i32> {
      self.navigator.as_ref().map(|navigator| navigator.id)
   }

   fn rust_pages(&self) -> Option<&[i32]> {
      self.navigator.as_ref()?.rust_pages.as_deref()
   }
}

struct Settings {
   next_id:        i32,
   slots:          SlotPool,
   /// Motion words for nodes built since the last batch went out. They run
   /// after the batch attaches those nodes.
   motion:         Vec<i32>,
   /// While a captured subtree builds: its captured slots and the ones they
   /// are rebound to.
   remap:          Vec<Vec<(i32, i32)>>,
   navigators:     HashSet<i32>,
   screen:         Option<Screen>,
   handlers:       HashMap<i32, Press>,
   plugins:        Vec<PluginInfo>,
   drafts:         HashMap<Field, String>,
   /// The line nodes in each console log box, replaced on every refresh.
   log_rows:       HashMap<i32, Vec<i32>>,
   /// A counter for `forceValue`, which the host applies when it changes.
   force_seq:      i64,
   /// What the last install did, shown on the install page.
   install_status: Option<(String, i64)>,
   /// The sheet or dialog over the top page.
   overlay:        Option<Overlay>,
   filters:        Filters,
   /// Plugins installed from Browse since it opened, which stay listed there
   /// to be turned on until Browse opens again, as on Valenced.
   browse_kept:    Vec<String>,
}

static SETTINGS: LazyLock<Mutex<Settings>> = LazyLock::new(|| {
   Mutex::new(Settings {
      next_id:        FIRST_ID,
      slots:          SlotPool {
         next:  SLOT_END,
         free:  Vec::new(),
         owned: HashMap::new(),
         retired: HashSet::new(),
      },
      motion:         Vec::new(),
      remap:          Vec::new(),
      navigators:     HashSet::new(),
      screen:         None,
      handlers:       HashMap::new(),
      plugins:        Vec::new(),
      drafts:         HashMap::new(),
      log_rows:       HashMap::new(),
      force_seq:      1 << 40,
      install_status: None,
      overlay:        None,
      browse_kept:    Vec::new(),
      filters:        Filters {
         plugins:        vec![PluginFilter::Configurable],
         match_all:      true,
         sort:           PluginSort::Name,
         reverse:        false,
         hidden_repos:   Vec::new(),
         browse_reverse: false,
      },
   })
});

static WORKER: OnceLock<Sender<Job>> = OnceLock::new();
/// Set while a [`Job::Log`] is queued, so a burst of lines costs one update.
static LOG_QUEUED: AtomicBool = AtomicBool::new(false);

fn settings() -> MutexGuard<'static, Settings> {
   SETTINGS.lock().unwrap_or_else(PoisonError::into_inner)
}

struct SettingsSink;

impl Sink for SettingsSink {
   fn ops(&self, batch: &[u8]) -> Action {
      rewrite_ops(batch)
   }

   fn dispatch(&self, frame: &[u8]) -> Action {
      filter_dispatch(frame)
   }
}

/// Hooks the UI bridge and starts the worker that answers presses.
pub fn start() {
   let (sender, receiver) = mpsc::channel::<Job>();
   if WORKER.set(sender).is_err() {
      log::warn!("settings: already started");
      return;
   }
   bridge::install(Box::new(SettingsSink));
   thread::spawn(move || {
      for job in receiver {
         act(&job);
         let plugins = matches!(
            job,
            Job::Press(_) | Job::Submit(_) | Job::Picked(_) | Job::Refresh
         )
         .then(phoenix_runtime::plugins);
         let ops = {
            let mut state = settings();
            if let Some(plugins) = plugins {
               let old = state
                  .plugins
                  .iter()
                  .map(|plugin| plugin.name.clone())
                  .collect::<Vec<_>>();
               state.plugins = plugins;
               let names = state
                  .plugins
                  .iter()
                  .map(|plugin| plugin.name.clone())
                  .collect::<Vec<_>>();
               state.drafts.retain(|field, _| {
                  match *field {
                     Field::Eval
                     | Field::Install
                     | Field::AddRepo
                     | Field::SearchPlugins
                     | Field::SearchBrowse
                     | Field::IconPack => true,
                     Field::Setting(index, _) | Field::Code(index) => {
                        old.get(index)
                           .is_some_and(|name| names.get(index).is_some_and(|new| new == name))
                     },
                  }
               });
            }
            let mut ops = state.run(job);
            if !state.motion.is_empty() {
               ops.push(Op::Motion {
                  words: std::mem::take(&mut state.motion),
               });
            }
            ops
         };
         if !ops.is_empty() && !bridge::apply_ops(&encode(&ops)) {
            log::warn!("settings: the UI update did not apply");
         }
      }
   });
   #[cfg(target_os = "android")]
   thread::spawn(|| {
      // Sunbird's banner first, since a banner replaces the one showing.
      phoenix_runtime::update::check_and_notify();
      crate::discord_update::check();
   });
   // Plugins update on their own here too; a newer Rusty shows its notice.
   #[cfg(not(target_os = "android"))]
   thread::spawn(phoenix_runtime::update::check_and_notify);
}

/// Opens the Discord update page on the worker, over the main page.
#[cfg(target_os = "android")]
fn open_discord_update() {
   if let Some(worker) = WORKER.get() {
      let _ = worker.send(Job::Press(Press::OpenMain));
      let _ = worker.send(Job::Press(Press::OpenDiscordUpdate));
   }
}

/// Rebuilds the open pages, for state that changed outside them.
pub fn refresh() {
   if let Some(worker) = WORKER.get() {
      let _ = worker.send(Job::Refresh);
   }
}

/// Refreshes the console page's log, if one is open.
pub fn log_changed() {
   if LOG_QUEUED.swap(true, Ordering::Relaxed) {
      return;
   }
   if let Some(worker) = WORKER.get()
      && worker.send(Job::Log).is_err()
   {
      LOG_QUEUED.store(false, Ordering::Relaxed);
   }
}

/// Hands the file picker's answer to the worker.
pub fn picked(picked: crate::picker::Picked) {
   if let Some(worker) = WORKER.get()
      && worker.send(Job::Picked(picked)).is_err()
   {
      log::warn!("settings: the worker stopped");
   }
}
