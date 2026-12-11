//! Rusty's theme engine. Phoenix draws everything from UI-op batches, so a
//! theme recolors the colors in every batch before Phoenix sees it, and an
//! icon pack swaps the `res://` icons for its own images. Screens already on
//! screen change as Phoenix redraws them; a restart applies a theme
//! everywhere.

use std::{
   collections::HashMap,
   path::PathBuf,
   sync::{
      Mutex,
      PoisonError,
      atomic::{
         AtomicBool,
         Ordering,
      },
   },
};

use phoenix_ui_mobile::{
   Op,
   Prop,
   prop,
};
use phoenix_wire::{
   Key,
   Value,
};

const FILE: &str = "themes.json";
/// Icon packs list a few hundred icons, so anything far larger is a wrong URL.
const PACK_LIMIT: usize = 1 << 20;

/// A built-in color theme: neutral grays take its hue, Discord's blurple its
/// accent.
pub struct ColorTheme {
   pub id:          &'static str,
   pub name:        &'static str,
   pub description: &'static str,
   /// Hue in degrees and saturation of its surfaces, `None` to keep grays.
   tint:            Option<(f32, f32)>,
   /// How dark surfaces become, 1 keeps them.
   darken:          f32,
   accent:          Option<u32>,
   /// Accent, darkest, dark, text and link, for the theme's preview dots.
   pub dots:        [u32; 5],
}

pub static COLOR_THEMES: &[ColorTheme] = &[
   ColorTheme {
      id:          "discord",
      name:        "Discord",
      description: "Default Discord colors.",
      tint:        None,
      darken:      1.0,
      accent:      None,
      dots:        [0xFF58_65F2, 0xFF1E_1F22, 0xFF2B_2D31, 0xFFFF_FFFF, 0xFF5C_9DEA],
   },
   ColorTheme {
      id:          "midnight",
      name:        "Midnight",
      description: "Navy surfaces and blue accents, after Midnight by refact0r.",
      tint:        Some((225.0, 0.45)),
      darken:      0.85,
      accent:      Some(0xFF5B_8DEF),
      dots:        [0xFF5B_8DEF, 0xFF0D_1220, 0xFF16_1D33, 0xFFF2_F4FF, 0xFF7A_A7FF],
   },
   ColorTheme {
      id:          "amoled",
      name:        "AMOLED",
      description: "True black surfaces for OLED screens.",
      tint:        Some((0.0, 0.0)),
      darken:      0.3,
      accent:      None,
      dots:        [0xFF58_65F2, 0xFF00_0000, 0xFF0D_0D0D, 0xFFFF_FFFF, 0xFF5C_9DEA],
   },
   ColorTheme {
      id:          "crimson",
      name:        "Crimson",
      description: "Deep red surfaces and a rose accent.",
      tint:        Some((350.0, 0.35)),
      darken:      0.85,
      accent:      Some(0xFFE0_475B),
      dots:        [0xFFE0_475B, 0xFF1F_0D11, 0xFF2E_161B, 0xFFFF_F0F2, 0xFFFF_7A8A],
   },
   ColorTheme {
      id:          "forest",
      name:        "Forest",
      description: "Green surfaces and a leaf accent.",
      tint:        Some((150.0, 0.3)),
      darken:      0.85,
      accent:      Some(0xFF3B_A55C),
      dots:        [0xFF3B_A55C, 0xFF0D_1A13, 0xFF15_261C, 0xFFF0_FFF5, 0xFF6F_D894],
   },
   ColorTheme {
      id:          "dracula",
      name:        "Dracula",
      description: "Purple-gray surfaces and a violet accent.",
      tint:        Some((260.0, 0.25)),
      darken:      0.9,
      accent:      Some(0xFFBD_93F9),
      dots:        [0xFFBD_93F9, 0xFF1E_1B29, 0xFF28_2A36, 0xFFF8_F8F2, 0xFF8B_E9FD],
   },
];

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct IconPack {
   pub name:  String,
   pub url:   String,
   pub icons: HashMap<String, String>,
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct Config {
   #[serde(default)]
   colors:    String,
   #[serde(default)]
   disabled:  bool,
   #[serde(default)]
   packs:     Vec<IconPack>,
   #[serde(default)]
   icon_pack: Option<usize>,
   /// Android's UI font: 0 Discord's, 1 the system's, 2 the imported one.
   #[serde(default)]
   font:      u8,
   /// A theme plugin's icon pack, as `<plugin>/<id>`, in place of `icon_pack`.
   #[serde(default)]
   plugin_pack: Option<String>,
   /// The emoji pack: a built-in one by id, or a theme plugin's as
   /// `<plugin>/<id>`. Unset draws the phone's emoji.
   #[serde(default)]
   emoji_pack: Option<String>,
}

/// An emoji pack to pick: its key, its name and where its pictures are.
pub struct EmojiChoice {
   pub key:    String,
   pub name:   String,
   pub plugin: bool,
   pub pack:   crate::emoji_packs::Pack,
}

fn naming(name: &str) -> crate::emoji_packs::Naming {
   use crate::emoji_packs::Naming;
   match name {
      "unified" => Naming::Unified,
      "noto" => Naming::Noto,
      "openmoji" => Naming::OpenMoji,
      _ => Naming::Twemoji,
   }
}

/// Every emoji pack: the built-in ones, then the running theme plugins'.
#[must_use]
pub fn emoji_choices() -> Vec<EmojiChoice> {
   let mut choices = crate::emoji_packs::BUILTIN
      .iter()
      .map(|builtin| {
         EmojiChoice {
            key:    builtin.id.to_owned(),
            name:   builtin.name.to_owned(),
            plugin: false,
            pack:   crate::emoji_packs::Pack {
               url:    builtin.url.to_owned(),
               naming: builtin.naming,
            },
         }
      })
      .collect::<Vec<_>>();
   for provided in phoenix_runtime::plugin_themes::provided() {
      for pack in provided.emoji_packs {
         choices.push(EmojiChoice {
            key:    plugin_key(&provided.plugin, &pack.id),
            name:   pack.name,
            plugin: true,
            pack:   crate::emoji_packs::Pack {
               url:    pack.url,
               naming: naming(&pack.naming),
            },
         });
      }
   }
   choices
}

/// The emoji pack picked, by key.
#[must_use]
pub fn emoji_pack() -> Option<String> {
   with_config(|config| config.emoji_pack.clone())
}

pub fn set_emoji_pack(key: Option<String>) {
   with_config(|config| config.emoji_pack = key);
   changed();
}

/// The picked emoji pack while it can be drawn: a built-in one, or a
/// theme plugin's while that plugin runs.
fn current_emoji_pack() -> Option<crate::emoji_packs::Pack> {
   let key = emoji_pack()?;
   emoji_choices()
      .into_iter()
      .find(|choice| choice.key == key)
      .map(|choice| choice.pack)
}

/// The id a theme plugin's color theme or icon pack is picked by.
#[must_use]
pub fn plugin_key(plugin: &str, id: &str) -> String {
   format!("{plugin}/{id}")
}

/// A theme plugin's color theme, kept for the rest of the run so it can be
/// handed out like the built-in ones. Each distinct theme is kept once.
fn leaked(plugin: &str, spec: &phoenix_runtime::plugin_themes::ColorSpec) -> &'static ColorTheme {
   static KEPT: Mutex<Vec<(String, &'static ColorTheme)>> = Mutex::new(Vec::new());
   let key = format!("{plugin}/{spec:?}");
   let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
   if let Some((_, theme)) = kept.iter().find(|(known, _)| *known == key) {
      return theme;
   }
   let text = |value: String| -> &'static str { Box::leak(value.into_boxed_str()) };
   let accent = spec.accent.unwrap_or(0xFF58_65F2);
   let theme: &'static ColorTheme = Box::leak(Box::new(ColorTheme {
      id:          text(plugin_key(plugin, &spec.id)),
      name:        text(spec.name.clone()),
      description: text(spec.description.clone()),
      tint:        spec.hue.map(|hue| (hue, spec.saturation.unwrap_or(0.3))),
      darken:      spec.darken,
      accent:      spec.accent,
      dots:        spec
         .dots
         .unwrap_or([accent, 0xFF1E_1F22, 0xFF2B_2D31, 0xFFFF_FFFF, accent]),
   }));
   kept.push((key, theme));
   theme
}

/// Every color theme to pick from: the built-in ones, then the running theme
/// plugins'.
#[must_use]
pub fn all_colors() -> Vec<&'static ColorTheme> {
   let mut all = COLOR_THEMES.iter().collect::<Vec<_>>();
   for provided in phoenix_runtime::plugin_themes::provided() {
      for spec in &provided.colors {
         all.push(leaked(&provided.plugin, spec));
      }
   }
   all
}

/// The running theme plugins' icon packs, with the key each is picked by.
#[must_use]
pub fn plugin_icon_packs() -> Vec<(String, phoenix_runtime::plugin_themes::IconPackSpec)> {
   phoenix_runtime::plugin_themes::provided()
      .into_iter()
      .flat_map(|provided| {
         provided
            .icon_packs
            .into_iter()
            .map(move |pack| (plugin_key(&provided.plugin, &pack.id), pack))
      })
      .collect()
}

/// The theme plugin icon pack picked, by key.
#[must_use]
pub fn plugin_pack() -> Option<String> {
   with_config(|config| config.plugin_pack.clone())
}

/// Picks a theme plugin's icon pack, which takes the place of any pack the
/// user added.
pub fn set_plugin_pack(key: Option<String>) {
   with_config(|config| {
      if key.is_some() {
         config.icon_pack = None;
      }
      config.plugin_pack = key;
   });
   changed();
}

static CONFIG: Mutex<Option<Config>> = Mutex::new(None);
/// Whether batches need recoloring, read on every batch without a lock.
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// Recolors by theme id, so a theme plugin registering late starts afresh.
static CACHE: Mutex<Option<(&'static str, HashMap<u32, u32>)>> = Mutex::new(None);

fn path() -> Option<PathBuf> {
   phoenix_runtime::state().map(|state| state.home.join(FILE))
}

fn with_config<T>(f: impl FnOnce(&mut Config) -> T) -> T {
   let mut guard = CONFIG.lock().unwrap_or_else(PoisonError::into_inner);
   let config = guard.get_or_insert_with(|| {
      path()
         .and_then(|path| std::fs::read(path).ok())
         .and_then(|bytes| serde_json::from_slice(&bytes).ok())
         .unwrap_or_default()
   });
   f(config)
}

fn changed() {
   with_config(|config| {
      if let Some(path) = path()
         && let Ok(bytes) = serde_json::to_vec_pretty(config)
         && let Err(err) = std::fs::write(&path, bytes)
      {
         log::warn!("themes: {}: {err}", path.display());
      }
      let colors = !config.colors.is_empty() && config.colors != "discord";
      ACTIVE.store(
         !config.disabled
            && (colors
               || config.icon_pack.is_some()
               || config.plugin_pack.is_some()
               || config.emoji_pack.is_some()),
         Ordering::Release,
      );
   });
   *CACHE.lock().unwrap_or_else(PoisonError::into_inner) = None;
   phoenix_runtime::refresh_settings();
}

/// Reads the saved choices once the runtime started, and puts back the font,
/// which Android's font cache forgets on every start.
pub fn load() {
   with_config(|_| {});
   changed();
   #[cfg(target_os = "android")]
   {
      let font = font();
      if font != 0 && !disabled() {
         let face = if font == 1 {
            crate::fonts::Face::System
         } else {
            crate::fonts::Face::Imported
         };
         if let Err(err) = crate::fonts::apply("rusty", face) {
            log::warn!("themes: font: {err}");
         }
      }
   }
   #[cfg(target_os = "ios")]
   {
      let font = font();
      if font != 0 && !disabled() {
         let face = if font == 1 {
            crate::ios_fonts::Face::System
         } else {
            crate::ios_fonts::Face::Imported
         };
         if let Err(err) = crate::ios_fonts::apply("rusty", face) {
            log::warn!("themes: font: {err}");
         }
      }
   }
}

#[must_use]
pub fn font() -> u8 {
   with_config(|config| config.font)
}

pub fn set_font(font: u8) {
   with_config(|config| config.font = font);
   changed();
}

#[must_use]
pub fn active() -> bool {
   ACTIVE.load(Ordering::Acquire)
}

#[must_use]
pub fn colors() -> &'static ColorTheme {
   let id = with_config(|config| config.colors.clone());
   if let Some(theme) = COLOR_THEMES.iter().find(|theme| theme.id == id) {
      return theme;
   }
   // A theme plugin's, while it runs; Discord's once it stops. Looked up
   // again only when the pick or the theme plugins change, since this runs
   // for every batch.
   static LAST: Mutex<Option<(u64, String, &'static ColorTheme)>> = Mutex::new(None);
   let generation = phoenix_runtime::plugin_themes::generation();
   let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
   if let Some((known, known_id, theme)) = last.as_ref()
      && *known == generation
      && *known_id == id
   {
      return theme;
   }
   let theme = all_colors()
      .into_iter()
      .find(|theme| theme.id == id)
      .unwrap_or(&COLOR_THEMES[0]);
   *last = Some((generation, id, theme));
   theme
}

pub fn set_colors(id: &str) {
   with_config(|config| config.colors = id.to_owned());
   changed();
}

#[must_use]
pub fn disabled() -> bool {
   with_config(|config| config.disabled)
}

pub fn set_disabled(disabled: bool) {
   with_config(|config| config.disabled = disabled);
   changed();
}

/// Back to Discord's colors and icons, keeping the installed packs.
pub fn reset() {
   with_config(|config| {
      config.colors = String::new();
      config.icon_pack = None;
      config.plugin_pack = None;
      config.emoji_pack = None;
   });
   changed();
}

#[must_use]
pub fn icon_packs() -> Vec<IconPack> {
   with_config(|config| config.packs.clone())
}

#[must_use]
pub fn icon_pack() -> Option<usize> {
   with_config(|config| config.icon_pack)
}

pub fn set_icon_pack(index: Option<usize>) {
   with_config(|config| {
      config.icon_pack = index;
      config.plugin_pack = None;
   });
   changed();
}

pub fn remove_icon_pack(index: usize) {
   with_config(|config| {
      if index < config.packs.len() {
         config.packs.remove(index);
      }
      config.icon_pack = match config.icon_pack {
         Some(current) if current == index => None,
         Some(current) if current > index => Some(current - 1),
         other => other,
      };
   });
   changed();
}

#[derive(serde::Deserialize)]
struct PackFile {
   name:  String,
   icons: HashMap<String, String>,
}

/// Downloads the icon pack at `url`, a JSON object with a `name` and `icons`
/// mapping Phoenix icon names (`ic_mana_home`) to https images, and selects
/// it. Call it off Discord's UI thread.
pub fn add_icon_pack(url: &str) -> Result<String, String> {
   let url = url.trim();
   if !url.starts_with("https://") {
      return Err("give an https:// link to an icon pack".to_owned());
   }
   let body = phoenix_runtime::fetch::get(url).map_err(|err| err.to_string())?;
   if body.len() > PACK_LIMIT {
      return Err("the icon pack is too large".to_owned());
   }
   let file =
      serde_json::from_slice::<PackFile>(&body).map_err(|err| format!("not an icon pack: {err}"))?;
   let icons = file
      .icons
      .into_iter()
      .filter(|(name, image)| !name.is_empty() && image.starts_with("https://"))
      .map(|(name, image)| (name.trim_start_matches("res://").to_owned(), image))
      .collect::<HashMap<_, _>>();
   if icons.is_empty() {
      return Err("the icon pack lists no https images".to_owned());
   }
   let name = file.name;
   with_config(|config| {
      config.packs.retain(|pack| pack.url != url);
      config.packs.push(IconPack {
         name: name.clone(),
         url: url.to_owned(),
         icons,
      });
      config.icon_pack = Some(config.packs.len() - 1);
   });
   changed();
   Ok(name)
}

// ---------------------------------------------------------------------------
// Recoloring.

fn to_hsl(rgb: u32) -> (f32, f32, f32) {
   #[expect(clippy::cast_precision_loss, reason = "channels are 8-bit")]
   let channel = |shift: u32| ((rgb >> shift) & 0xFF) as f32 / 255.0;
   let (r, g, b) = (channel(16), channel(8), channel(0));
   let max = r.max(g).max(b);
   let min = r.min(g).min(b);
   let l = (max + min) / 2.0;
   if (max - min).abs() < f32::EPSILON {
      return (0.0, 0.0, l);
   }
   let d = max - min;
   let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
   let h = if (max - r).abs() < f32::EPSILON {
      (g - b) / d + if g < b { 6.0 } else { 0.0 }
   } else if (max - g).abs() < f32::EPSILON {
      (b - r) / d + 2.0
   } else {
      (r - g) / d + 4.0
   };
   (h * 60.0, s, l)
}

fn from_hsl(h: f32, s: f32, l: f32) -> u32 {
   let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
   let hp = (h.rem_euclid(360.0)) / 60.0;
   let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
   let (r, g, b) = match hp {
      h if h < 1.0 => (c, x, 0.0),
      h if h < 2.0 => (x, c, 0.0),
      h if h < 3.0 => (0.0, c, x),
      h if h < 4.0 => (0.0, x, c),
      h if h < 5.0 => (x, 0.0, c),
      _ => (c, 0.0, x),
   };
   let m = l - c / 2.0;
   #[expect(
      clippy::cast_possible_truncation,
      clippy::cast_sign_loss,
      reason = "clamped to 0..=255"
   )]
   let byte = |v: f32| ((v + m).clamp(0.0, 1.0) * 255.0).round() as u32;
   (byte(r) << 16) | (byte(g) << 8) | byte(b)
}

fn transform(theme: &ColorTheme, argb: u32) -> u32 {
   let alpha = argb & 0xFF00_0000;
   let (h, s, l) = to_hsl(argb & 0x00FF_FFFF);
   // Discord's blurple and its shades.
   if let Some(accent) = theme.accent
      && (220.0..=250.0).contains(&h)
      && s > 0.45
      && (0.35..=0.8).contains(&l)
   {
      return alpha | (accent & 0x00FF_FFFF);
   }
   let Some((hue, saturation)) = theme.tint else {
      return argb;
   };
   if s > 0.15 {
      return argb;
   }
   let (s, l) = if l < 0.5 {
      (saturation, l * theme.darken)
   } else {
      // Text and icons keep their brightness and take only a hint of the hue.
      (saturation * (1.0 - l) * 0.8, l)
   };
   alpha | from_hsl(hue, s, l)
}

fn recolor_value(theme: &ColorTheme, value: &mut Value, cache: &mut HashMap<u32, u32>) -> bool {
   let mut recolor = |argb: u32| *cache.entry(argb).or_insert_with(|| transform(theme, argb));
   match value {
      Value::I64(color) => {
         #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "ARGB")]
         let old = *color as u32;
         let new = recolor(old);
         *color = i64::from(new);
         new != old
      },
      Value::I32(color) => {
         #[expect(clippy::cast_sign_loss, reason = "ARGB")]
         let old = *color as u32;
         let new = recolor(old);
         #[expect(clippy::cast_possible_wrap, reason = "ARGB")]
         let wrapped = new as i32;
         *color = wrapped;
         new != old
      },
      Value::Arr(items) => {
         let mut changed = false;
         for item in items {
            changed |= recolor_value(theme, item, cache);
         }
         changed
      },
      _ => false,
   }
}

const COLOR_KEYS: [Prop; 17] = [
   prop!("background"),
   prop!("activeBackground"),
   Prop::COLOR,
   Prop::TINT,
   prop!("borderColor"),
   prop!("scrimColor"),
   prop!("handleColor"),
   prop!("placeholderColor"),
   prop!("navScrimColor"),
   prop!("elevationColor"),
   prop!("fallback"),
   prop!("bg"),
   prop!("focusBorderColor"),
   prop!("activeBorderColor"),
   prop!("color"),
   // Lists of colors: the chat's and the sidebar's backgrounds are gradients.
   prop!("backgroundGradient"),
   prop!("textGradient"),
];

fn is_color(key: Key) -> bool {
   COLOR_KEYS.iter().any(|prop| prop.key() == key)
}

/// The same keys as style maps name them, which carry strings, not keys.
const COLOR_NAMES: [&str; 16] = [
   "background",
   "backgroundColor",
   "activeBackground",
   "color",
   "tint",
   "tintColor",
   "borderColor",
   "scrimColor",
   "handleColor",
   "placeholderColor",
   "navScrimColor",
   "elevationColor",
   "fallback",
   "bg",
   "focusBorderColor",
   "activeBorderColor",
];

/// Recolors the colors nested in shadows, blurs and text spans.
fn recolor_nested(theme: &ColorTheme, value: &mut Value, cache: &mut HashMap<u32, u32>) -> bool {
   match value {
      Value::Obj(fields) => {
         let mut changed = false;
         for (key, field) in fields.iter_mut() {
            changed |= if is_color(*key) {
               recolor_value(theme, field, cache)
            } else {
               recolor_nested(theme, field, cache)
            };
         }
         changed
      },
      Value::Arr(items) => {
         let mut changed = false;
         for item in items {
            changed |= recolor_nested(theme, item, cache);
         }
         changed
      },
      Value::Map(pairs) => {
         let mut changed = false;
         for (name, field) in pairs.iter_mut() {
            changed |= if COLOR_NAMES.contains(&name.as_str()) {
               recolor_value(theme, field, cache)
            } else {
               recolor_nested(theme, field, cache)
            };
         }
         changed
      },
      _ => false,
   }
}

/// The first word of Discord's press programs: a view's fill and border at
/// rest and while pressed, which rows, buttons and message highlights run.
const PRESS_PROGRAM: i32 = 1_000_317_388;
/// Where a press program counts its color entries; each entry after it is
/// `[channel, at rest, pressed, flag]`.
const PRESS_COUNT: usize = 20;
/// The background and border channels, whose entries hold ARGB colors.
const PRESS_COLORS: [i32; 2] = [8, 10];

/// Recolors the colors a press program holds.
fn recolor_program(theme: &ColorTheme, words: &mut [i32], cache: &mut HashMap<u32, u32>) -> bool {
   if words.first() != Some(&PRESS_PROGRAM) {
      return false;
   }
   let Some(count) = words.get(PRESS_COUNT).and_then(|count| usize::try_from(*count).ok()) else {
      return false;
   };
   let Some(entries) = words
      .get_mut(PRESS_COUNT + 1..)
      .and_then(|rest| rest.get_mut(..count.checked_mul(4)?))
   else {
      return false;
   };
   let mut changed = false;
   for entry in entries.as_chunks_mut::<4>().0 {
      if !PRESS_COLORS.contains(&entry[0]) {
         continue;
      }
      for word in &mut entry[1..3] {
         let old = word.cast_unsigned();
         let new = *cache.entry(old).or_insert_with(|| transform(theme, old));
         *word = new.cast_signed();
         changed |= new != old;
      }
   }
   changed
}

/// Recolors `ops` for the chosen theme and swaps icons for the chosen pack.
/// Returns whether anything changed.
pub fn apply(ops: &mut [Op]) -> bool {
   if !active() {
      return false;
   }
   let theme = colors();
   let (pack, plugin_pack) = with_config(|config| {
      (
         config
            .icon_pack
            .and_then(|index| config.packs.get(index))
            .map(|pack| pack.icons.clone()),
         config.plugin_pack.clone(),
      )
   });
   let pack = pack.or_else(|| {
      let key = plugin_pack?;
      plugin_icon_packs()
         .into_iter()
         .find(|(known, _)| *known == key)
         .map(|(_, pack)| pack.icons)
   });
   let mut guard = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
   if guard.as_ref().is_none_or(|(id, _)| *id != theme.id) {
      *guard = Some((theme.id, HashMap::new()));
   }
   let Some((_, cache)) = guard.as_mut() else {
      return false;
   };
   let mut changed = false;
   for op in ops.iter_mut() {
      let (Op::Create { props, .. } | Op::Update { props, .. }) = op else {
         continue;
      };
      for (key, value) in props.iter_mut() {
         if *key == Prop::URI {
            if let (Some(icons), Value::Str(uri)) = (&pack, &mut *value)
               && let Some(name) = uri.strip_prefix("res://")
               && let Some(image) = icons.get(name)
            {
               *uri = image.clone();
               changed = true;
            }
         } else if theme.tint.is_some() || theme.accent.is_some() {
            changed |= if let Value::Words(words) = value {
               recolor_program(theme, words, cache)
            } else if is_color(key.key()) {
               recolor_value(theme, value, cache)
            } else {
               recolor_nested(theme, value, cache)
            };
         }
      }
   }
   drop(guard);
   if let Some(pack) = current_emoji_pack() {
      changed |= crate::emoji_packs::apply(ops, &pack);
   }
   changed
}
