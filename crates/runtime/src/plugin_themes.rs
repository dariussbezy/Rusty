//! Themes that plugins provide, like Valenced's theme plugins: color themes
//! and icon packs a plugin registers through `phoenix.themePacks`, listed on
//! the Themes screen beside the built-in ones while the plugin runs.
//!
//! A plugin that registered anything is a theme plugin from then on: it
//! leaves the Plugins page for **Manage theme plugins** on the Themes screen.
//! Stopping or removing it takes its themes away, and a pick that named one
//! falls back to Discord's.

use std::{
   collections::{
      BTreeSet,
      HashMap,
   },
   sync::{
      Mutex,
      PoisonError,
   },
};

/// Remembers which plugins are theme plugins, so they stay off the Plugins
/// page while they are off too.
const THEME_PLUGINS_FILE: &str = "theme-plugins.json";
/// Icon packs map Discord's icon names to images: a few hundred at most.
const MAX_ICONS: usize = 2000;

/// A color theme, recoloring Discord's grays toward `hue` and its blurple
/// toward `accent`.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct ColorSpec {
   pub id:          String,
   pub name:        String,
   #[serde(default)]
   pub description: String,
   /// Hue in degrees of the surfaces, with `saturation` from 0 to 1. Leave
   /// both out to keep Discord's grays.
   #[serde(default)]
   pub hue:         Option<f32>,
   #[serde(default)]
   pub saturation:  Option<f32>,
   /// How dark surfaces become: 1 keeps them, 0.8 is darker.
   #[serde(default = "one")]
   pub darken:      f32,
   /// ARGB, like `0xff5b8def`, in place of blurple.
   #[serde(default)]
   pub accent:      Option<u32>,
   /// Accent, darkest, dark, text and link, for the preview dots.
   #[serde(default)]
   pub dots:        Option<[u32; 5]>,
}

const fn one() -> f32 {
   1.0
}

/// An icon pack: Discord's icon names (`ic_mana_home`) to `https://` images.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct IconPackSpec {
   pub id:    String,
   pub name:  String,
   pub icons: HashMap<String, String>,
}

/// An emoji pack: an `https://` picture per Unicode emoji, with `{}` in
/// `url` for the emoji's file name, which `naming` says how to spell.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EmojiPackSpec {
   pub id:     String,
   pub name:   String,
   pub url:    String,
   /// `twemoji` (`1f44d-1f3fb`, U+FE0F only in joined emoji), `unified`
   /// (every code point), `noto` (`emoji_u1f44d_1f3fb`) or `openmoji`
   /// (`1F44D-1F3FB`).
   #[serde(default = "twemoji")]
   pub naming: String,
}

fn twemoji() -> String {
   "twemoji".to_owned()
}

const NAMINGS: [&str; 4] = ["twemoji", "unified", "noto", "openmoji"];

/// What `phoenix.themePacks.register` takes.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Registration {
   #[serde(default)]
   pub colors:     Vec<ColorSpec>,
   #[serde(default)]
   pub icon_packs: Vec<IconPackSpec>,
   #[serde(default)]
   pub emoji_packs: Vec<EmojiPackSpec>,
}

/// One plugin's themes.
#[derive(Clone, Debug)]
pub struct Provided {
   pub plugin:      String,
   pub colors:      Vec<ColorSpec>,
   pub icon_packs:  Vec<IconPackSpec>,
   pub emoji_packs: Vec<EmojiPackSpec>,
}

static REGISTERED: Mutex<Vec<Provided>> = Mutex::new(Vec::new());
/// Counts changes to [`REGISTERED`], so callers can keep what they derived.
static GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Changes whenever a theme plugin registers or loses its themes.
#[must_use]
pub fn generation() -> u64 {
   GENERATION.load(std::sync::atomic::Ordering::Acquire)
}

fn safe_id(id: &str) -> bool {
   (1..=64).contains(&id.len())
      && id
         .bytes()
         .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

impl Registration {
   fn check(&self) -> Result<(), String> {
      for theme in &self.colors {
         if !safe_id(&theme.id) {
            return Err(format!("color theme id {:?}: use letters, digits, - and _", theme.id));
         }
         if theme.name.trim().is_empty() {
            return Err(format!("color theme {}: give it a name", theme.id));
         }
         if !(0.0..=360.0).contains(&theme.hue.unwrap_or(0.0))
            || !(0.0..=1.0).contains(&theme.saturation.unwrap_or(0.0))
            || !(0.2..=1.0).contains(&theme.darken)
         {
            return Err(format!(
               "color theme {}: hue is 0 to 360, saturation 0 to 1, darken 0.2 to 1",
               theme.id
            ));
         }
      }
      for pack in &self.icon_packs {
         if !safe_id(&pack.id) {
            return Err(format!("icon pack id {:?}: use letters, digits, - and _", pack.id));
         }
         if pack.icons.len() > MAX_ICONS {
            return Err(format!("icon pack {}: more than {MAX_ICONS} icons", pack.id));
         }
         if let Some((name, _)) = pack.icons.iter().find(|(_, url)| !url.starts_with("https://")) {
            return Err(format!("icon pack {}: {name} is not an https:// image", pack.id));
         }
      }
      for pack in &self.emoji_packs {
         if !safe_id(&pack.id) {
            return Err(format!("emoji pack id {:?}: use letters, digits, - and _", pack.id));
         }
         if pack.name.trim().is_empty() {
            return Err(format!("emoji pack {}: give it a name", pack.id));
         }
         if !pack.url.starts_with("https://") || !pack.url.contains("{}") {
            return Err(format!(
               "emoji pack {}: url is an https:// link with {{}} for the emoji's file name",
               pack.id
            ));
         }
         if !NAMINGS.contains(&pack.naming.as_str()) {
            return Err(format!(
               "emoji pack {}: naming is twemoji, unified, noto or openmoji",
               pack.id
            ));
         }
      }
      Ok(())
   }
}

/// Sets `plugin`'s themes to what `json` names, replacing what it registered
/// before.
pub fn register(plugin: &str, json: &str) -> Result<(), String> {
   let registration =
      serde_json::from_str::<Registration>(json).map_err(|err| format!("themePacks: {err}"))?;
   registration.check()?;
   {
      let mut registered = REGISTERED.lock().unwrap_or_else(PoisonError::into_inner);
      registered.retain(|provided| provided.plugin != plugin);
      registered.push(Provided {
         plugin:     plugin.to_owned(),
         colors:     registration.colors,
         icon_packs: registration.icon_packs,
         emoji_packs: registration.emoji_packs,
      });
   }
   GENERATION.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
   remember(plugin);
   crate::refresh_settings();
   Ok(())
}

/// Takes `plugin`'s themes away, when it stops, reloads or is removed.
pub fn unregister(plugin: &str) {
   let removed = {
      let mut registered = REGISTERED.lock().unwrap_or_else(PoisonError::into_inner);
      let before = registered.len();
      registered.retain(|provided| provided.plugin != plugin);
      registered.len() != before
   };
   if removed {
      GENERATION.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
      crate::refresh_settings();
   }
}

/// Every running theme plugin's themes, in the order they registered.
#[must_use]
pub fn provided() -> Vec<Provided> {
   REGISTERED
      .lock()
      .unwrap_or_else(PoisonError::into_inner)
      .clone()
}

fn file() -> Option<std::path::PathBuf> {
   crate::state().map(|state| state.home.join(THEME_PLUGINS_FILE))
}

fn known() -> BTreeSet<String> {
   file()
      .and_then(|path| std::fs::read(path).ok())
      .and_then(|bytes| serde_json::from_slice(&bytes).ok())
      .unwrap_or_default()
}

fn remember(plugin: &str) {
   let mut names = known();
   if !names.insert(plugin.to_owned()) {
      return;
   }
   let Some(path) = file() else {
      return;
   };
   match serde_json::to_vec(&names) {
      Ok(bytes) => {
         if let Err(err) = crate::atomic_file::write_if_changed(&path, &bytes) {
            log::warn!("{}: {err}", path.display());
         }
      },
      Err(err) => log::warn!("{THEME_PLUGINS_FILE}: {err}"),
   }
}

/// Whether `plugin` is a theme plugin, which the Plugins page leaves to
/// **Manage theme plugins**.
#[must_use]
pub fn is_theme_plugin(plugin: &str) -> bool {
   known().contains(plugin)
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn checks_ids_ranges_and_image_links() {
      let good = r#"{"colors":[{"id":"ocean","name":"Ocean","hue":200,"saturation":0.4,"darken":0.9,"accent":4283983346}],
         "iconPacks":[{"id":"round","name":"Round","icons":{"ic_mana_home":"https://example.com/home.png"}}]}"#;
      let parsed = serde_json::from_str::<Registration>(good).unwrap();
      assert!(parsed.check().is_ok());
      let bad = r#"{"iconPacks":[{"id":"x","name":"X","icons":{"ic_mana_home":"http://example.com/a.png"}}]}"#;
      assert!(serde_json::from_str::<Registration>(bad).unwrap().check().is_err());
      let range = r#"{"colors":[{"id":"x","name":"X","hue":400}]}"#;
      assert!(serde_json::from_str::<Registration>(range).unwrap().check().is_err());
   }
}
