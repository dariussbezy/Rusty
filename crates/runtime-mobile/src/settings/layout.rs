//! Rusty's pages, laid out like Valenced's: a hub with navigation rows, an
//! About page, plugin cards, a Browse page with Install buttons and an
//! Advanced page for repositories and updates.

use phoenix_runtime::{
   PluginInfo,
   repos::{
      self,
      Fetch,
   },
   update::{
      Catalog,
      Listed,
   },
};
use phoenix_ui_mobile::{
   Prop,
   ViewKind,
   prop,
   templates,
};
use phoenix_wire::Value;

use crate::settings::{
   Field,
   ICON_CONSOLE,
   ICON_FILE,
   ICON_PLUGIN,
   ICON_RELOAD,
   Press,
   cards::{
      card,
      column,
      grow,
      label,
      line,
      node,
      pill,
      row,
   },
   console::log_line,
   pages::{
      channel_section,
      debug_section,
      updates_section,
   },
   rows::{
      InputKind,
      button_row,
      section,
      switch_row,
      text_field,
   },
   theme::Color,
   tree::{
      Tree,
      text,
   },
};

const ICON_RUSTY: &str = "res://ic_mana_mana";
const ICON_SOURCE: &str = "res://ic_mana_browser_link";
const ICON_LICENSE: &str = "res://ic_mana_paper_lock";
const ICON_BOOK: &str = "res://ic_mana_book";
const ICON_SETTINGS: &str = "res://ic_mana_settings_circle";
const ICON_REPO: &str = "res://ic_mana_cloud_upload";
const ICON_LOCK: &str = "res://ic_mana_privacy_and_safety";
const ICON_FILTER: &str = "res://ic_mana_filter";

/// A row that opens a page: `label`, a muted `value` and a chevron, like
/// Discord's own settings rows. `root > row > [label, wrap > inner > value,
/// chevron]`
pub fn nav_row(title: &str, value: &str, press: Press) -> Tree {
   let mut root = Tree::from_template(&templates().value_row);
   root.props.retain(|(key, _)| !super::rows::is_radius(*key));
   root.set(Prop::ACCESSIBILITY_LABEL, Some(text(title)));
   root.set(
      Prop::ACCESSIBILITY_ID,
      Some(text(&format!("phoenix-{title}"))),
   );
   if let Some(row) = root.kids.first_mut() {
      if let Some(label_node) = row.kids.get_mut(0) {
         label_node.set(Prop::TEXT, Some(text(title)));
      }
      if let Some(value_node) = row
         .kids
         .get_mut(1)
         .and_then(|wrap| wrap.kids.get_mut(0))
         .and_then(|inner| inner.kids.get_mut(0))
      {
         value_node.set(Prop::TEXT, Some(text(value)));
      }
   }
   root.press = Some(press);
   root
}

/// An icon, a title over a muted subtitle, and no switch, like Valenced's
/// info rows. Pressable when `press` is set.
pub fn info_row(icon: &str, title: &str, subtitle: Option<&str>, press: Option<Press>) -> Tree {
   let mut root = switch_row(Some(icon), title, subtitle, false, Press::Back, Press::Back);
   if let Some(row) = root.kids.first_mut()
      && row.kids.len() > 2
   {
      row.kids.remove(2);
   }
   root.set(Prop::ACCESSIBILITY_CHECKED, None);
   root.press = press;
   if press.is_none() {
      root.set(Prop::ON, None);
      root.set(Prop::ROLE, None);
   }
   root
}

fn icon(uri: &str, size: f64) -> Tree {
   node(
      ViewKind::Image,
      vec![
         (Prop::URI, text(uri)),
         (prop!("width"), Value::F64(size)),
         (Prop::HEIGHT, Value::F64(size)),
         (Prop::TINT, Value::I64(Color::Text.argb())),
         (prop!("scale"), Value::Str("fit".to_owned())),
      ],
      Vec::new(),
   )
}

pub fn danger_pill(text_value: &str, press: Press) -> Tree {
   let mut tree = pill(text_value, press);
   let red = Color::Error.argb();
   tree.set(prop!("background"), Some(Value::I64(red)));
   tree.set(prop!("activeBackground"), Some(Value::I64(red & 0xCCFF_FFFF)));
   tree
}

/// A section header over cards, which Phoenix's groups would shrink.
fn card_list(title: &str, cards: Vec<Tree>) -> Tree {
   let mut kids = Vec::new();
   if !title.is_empty() {
      let mut header = Tree::from_template(&templates().header);
      header.set(Prop::TEXT, Some(text(title)));
      kids.push(header);
   }
   kids.extend(cards);
   column(12.0, kids)
}

/// Valenced's plugin card: icon, bold name and what trails it, then the
/// description.
fn listing_card(name: &str, description: &str, trailing: Tree) -> Tree {
   let mut kids = vec![row(12.0, vec![
      icon(ICON_PLUGIN, 22.0),
      grow(label(name, 18.0, 700, Color::Text.argb())),
      trailing,
   ])];
   if !description.is_empty() {
      kids.push(line(description, Color::Text.argb()));
   }
   card(kids)
}

fn status_line(message: &str, color: i64) -> Tree {
   let mut line = log_line(&[(message.to_owned(), color)]);
   line.set(Prop::FONT_FAMILY, None);
   line.set(Prop::FONT_SIZE, Some(Value::F64(14.0)));
   line.set(Prop::LINE_HEIGHT, Some(Value::F64(18.0)));
   line
}

fn enabled_count(plugins: &[PluginInfo]) -> usize {
   plugins.iter().filter(|plugin| plugin.state.is_on()).count()
}

/// The page Discord's Settings row opens.
pub fn hub_sections(plugins: &[PluginInfo]) -> Vec<Tree> {
   let repos = repos::list().len();
   updates_section()
      .into_iter()
      .chain([section("Rusty", vec![
         nav_row("Rusty", phoenix_runtime::update::VERSION, Press::OpenAbout),
         nav_row(
            "Plugins",
            &format!("{} enabled", enabled_count(plugins)),
            Press::OpenPlugins,
         ),
         nav_row("Browse Plugins", "", Press::OpenInstall),
         nav_row(
            "Repositories & updates",
            &format!("{repos} {}", if repos == 1 { "repository" } else { "repositories" }),
            Press::OpenAdvanced,
         ),
      ])])
      .collect()
}

pub fn about_sections() -> Vec<Tree> {
   let hooks = if cfg!(target_os = "ios") {
      "libphoenix.dylib (vtable slot swap)"
   } else {
      "libphoenix.so (ShadowHook)"
   };
   let mut sections = vec![
      section("Rusty", vec![
         info_row(ICON_RUSTY, "Rusty", Some(phoenix_runtime::update::VERSION), None),
         info_row(ICON_REPO, "Loader", Some(hooks), None),
         info_row(
            ICON_SOURCE,
            "Source Code",
            Some(phoenix_runtime::update::SITE),
            Some(Press::OpenSite),
         ),
         info_row(ICON_LICENSE, "License", Some("EUPL-1.2"), None),
         info_row(ICON_BOOK, "Based on", Some("Sunbird (sunbird.tools)"), None),
      ]),
      section("Versions", vec![
         info_row(ICON_CONSOLE, "Plugin runtime", Some("QuickJS (rquickjs)"), None),
         info_row(ICON_PLUGIN, "WASM runtime", Some("wasmtime (Pulley)"), None),
      ]),
      section("Actions", vec![
         info_row(ICON_RELOAD, "Check for updates", None, Some(Press::CheckUpdates)),
         info_row(
            ICON_CONSOLE,
            "Console",
            Some("Logs and a JavaScript prompt"),
            Some(Press::OpenConsole),
         ),
      ]),
   ];
   sections.extend(channel_section());
   sections.push(debug_section());
   sections
}

/// Installed plugins, one card each, with Browse Plugins first in place of
/// Valenced's add button.
pub fn plugins_sections(plugins: &[PluginInfo]) -> Vec<Tree> {
   let mut sections = vec![section("", vec![info_row(
      ICON_PLUGIN,
      "Browse Plugins",
      Some("Install plugins from your repositories"),
      Some(Press::OpenInstall),
   )])];
   if plugins.is_empty() {
      sections.push(section("", vec![info_row(
         ICON_FILTER,
         "No plugins installed",
         None,
         None,
      )]));
   }
   for (index, plugin) in plugins.iter().enumerate() {
      let row = if plugin.state.supported() {
         let subtitle = plugin
            .state
            .error()
            .map(|error| format!("Failed: {error}"))
            .or_else(|| plugin.header.description.clone());
         switch_row(
            Some(ICON_PLUGIN),
            &plugin.name,
            subtitle.as_deref(),
            plugin.state.is_on(),
            Press::OpenPlugin(index),
            Press::Toggle(index),
         )
      } else {
         info_row(
            ICON_PLUGIN,
            &plugin.name,
            Some("Unsupported on this device"),
            Some(Press::OpenPlugin(index)),
         )
      };
      sections.push(section("", vec![row]));
   }
   sections
}

/// One listing as Browse shows it, trailing Install, or Settings once it is
/// installed.
fn browse_card(plugin: &Listed, plugins: &[PluginInfo], install: Press) -> Tree {
   let description = plugin.warning.as_ref().map_or_else(
      || plugin.description.clone(),
      |warning| format!("{} \u{26A0} {warning}", plugin.description),
   );
   let trailing = match plugins
      .iter()
      .position(|other| other.name == plugin.name)
   {
      Some(index) => pill("Settings", Press::OpenPlugin(index)),
      None => pill("Install", install),
   };
   listing_card(&plugin.name, &description, trailing)
}

/// Every plugin Rusty's catalog and the repositories list, by name, the first
/// listing of a name winning.
pub fn browse_sections(
   status: Option<&(String, i64)>,
   plugins: &[PluginInfo],
   url_draft: &str,
) -> Vec<Tree> {
   let mut problems = Vec::new();
   let mut listings = Vec::<(Listed, Press)>::new();
   match phoenix_runtime::update::catalog() {
      Catalog::Loaded(listed) => {
         for (index, plugin) in listed.into_iter().enumerate() {
            listings.push((plugin, Press::Listed(index)));
         }
      },
      Catalog::Failed(err) => problems.push(format!("Rusty Plugins: {err}")),
      Catalog::Unfetched | Catalog::Loading => {},
   }
   let mut loading = false;
   for (repo_index, repo) in repos::list().into_iter().enumerate() {
      match &repo.state {
         Fetch::Loaded(listed) => {
            for (index, plugin) in listed.iter().enumerate() {
               listings.push((plugin.clone(), Press::RepoListed(repo_index, index)));
            }
         },
         Fetch::Failed(err) => problems.push(format!("{}: {err}", repo.label())),
         Fetch::Unfetched | Fetch::Loading => loading = true,
      }
   }
   listings.retain(|(plugin, _)| plugin.platform.supported());
   listings.sort_by_key(|(plugin, _)| plugin.name.to_lowercase());
   listings.dedup_by(|later, earlier| later.0.name == earlier.0.name);

   let mut sections = Vec::new();
   if let Some((message, color)) = status {
      sections.push(section("", vec![status_line(message, *color)]));
   }
   for problem in problems {
      sections.push(section("", vec![status_line(
         &format!("Didn't load {problem}"),
         Color::Error.argb(),
      )]));
   }
   if loading {
      sections.push(section("", vec![button_row(
         "Loading repositories...",
         ICON_PLUGIN,
         None,
         false,
      )]));
   }
   sections.push(card_list(
      "",
      listings
         .iter()
         .map(|(plugin, press)| browse_card(plugin, plugins, *press))
         .collect(),
   ));
   sections.extend([
      section("Install from a URL", vec![text_field(
         Field::Install,
         Some(ICON_PLUGIN),
         "https://example.com/plugin.js",
         url_draft,
         InputKind::Text,
      )]),
      section("Install from a file", vec![button_row(
         "Choose a .js or .wasm file",
         ICON_FILE,
         Some(Press::PickFile),
         false,
      )]),
   ]);
   sections
}

/// Valenced's Advanced page: add a repository, the repositories, updates.
pub fn advanced_sections(status: Option<&(String, i64)>, repo_draft: &str) -> Vec<Tree> {
   let mut sections = vec![section("Repository URL", vec![text_field(
      Field::AddRepo,
      None,
      "https://plugins.example/index.json or owner/repo",
      repo_draft,
      InputKind::Text,
   )])];
   sections.push(column(0.0, vec![super::cards::button(
      "Add repository",
      Press::AddRepo,
   )]));
   if let Some((message, color)) = status {
      sections.push(section("", vec![status_line(message, *color)]));
   }
   let mut cards = vec![card(vec![row(12.0, vec![
      icon(ICON_LOCK, 24.0),
      grow(column(2.0, vec![
         label("Rusty", 17.0, 700, Color::Text.argb()),
         label("Plugins built into Rusty.", 14.0, 400, Color::Muted.argb()),
      ])),
   ])])];
   for (index, repo) in repos::list().iter().enumerate() {
      let detail = match &repo.state {
         Fetch::Loaded(listed) => format!("{} plugins \u{00B7} {}", listed.len(), repo.url),
         Fetch::Failed(err) => format!("Didn't load: {err}"),
         Fetch::Unfetched | Fetch::Loading => repo.url.clone(),
      };
      cards.push(card(vec![row(12.0, vec![
         icon(ICON_REPO, 24.0),
         grow(column(2.0, vec![
            label(&repo.label(), 17.0, 700, Color::Text.argb()),
            label(&detail, 14.0, 400, Color::Muted.argb()),
         ])),
         danger_pill("Remove", Press::RemoveRepo(index)),
      ])]));
   }
   sections.push(card_list("Repositories", cards));
   sections.push(section("Updates", vec![
      info_row(
         ICON_RELOAD,
         "Check for updates",
         Some("Rusty, and plugins from Rusty and your repositories"),
         Some(Press::CheckUpdates),
      ),
      info_row(
         ICON_REPO,
         "Refresh repositories",
         Some("Load every repository's plugin list again"),
         Some(Press::RefreshRepos),
      ),
   ]));
   sections.push(section("Advanced", vec![info_row(
      ICON_SETTINGS,
      "Restore default repository",
      Some("Add Sunbird Plugins back"),
      Some(Press::RestoreRepo),
   )]));
   sections
}
