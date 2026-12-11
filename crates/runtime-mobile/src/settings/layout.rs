//! Rusty's pages, sheets and dialogs, laid out like Valenced's
//! (`bundle/src/plugins/start/settings*` in Valenced): the Rusty section in
//! Settings, the Rusty page, plugin cards with search and Filter & Sort,
//! Browse with install confirmations, the plugin options sheet and Advanced.

use phoenix_runtime::{
   PluginInfo,
   PluginState,
   repos::{
      self,
      Fetch,
      Person,
   },
   update::{
      self,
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
   AuthorsOf,
   Field,
   FilterPage,
   Filters,
   ICON_CHECK,
   ICON_CONSOLE,
   ICON_FILE,
   ICON_PLUGIN,
   ICON_RELOAD,
   Listing,
   Overlay,
   PluginFilter,
   PluginSort,
   Press,
   ReloadFor,
   cards::{
      BLURPLE,
      SURFACE,
      TRACK,
      WHITE,
      column,
      grow,
      label,
      node,
      row,
   },
   pages::updates_section,
   rows::{
      InputKind,
      button_row,
      section,
      switch_row,
      text_field,
   },
   theme::{
      Color,
      template_color,
   },
   tree::{
      Tree,
      text,
   },
};

const ICON_RUSTY: &str = "res://ic_mana_settings_info";
const ICON_SETTINGS: &str = "res://ic_mana_settings";
const ICON_GLOBE: &str = "res://ic_mana_globe_earth";
const ICON_LOCK: &str = "res://ic_mana_lock";
const ICON_ID: &str = "res://ic_mana_id";
const ICON_INFO: &str = "res://ic_mana_circle_information";
const ICON_FLAG: &str = "res://ic_mana_flag";
const ICON_TRASH: &str = "res://ic_mana_trash";
const ICON_STOP: &str = "res://ic_mana_hand_request_speak";
const ICON_PLAY: &str = "res://ic_mana_play";
const ICON_CLEAR: &str = "res://ic_mana_file_warning";
const ICON_DOWNLOAD: &str = "res://ic_mana_download";
const ICON_FILTERS: &str = "res://ic_mana_filters_horizontal";
const ICON_PLUS: &str = "res://ic_mana_plus_large";
const ICON_MORE: &str = "res://ic_mana_more_vertical";
const ICON_PAPER: &str = "res://ic_mana_paper";
const ICON_LINK: &str = "res://ic_mana_link";
const ICON_SHIELD: &str = "res://ic_mana_shield";
const ICON_WRENCH: &str = "res://ic_mana_wrench";
const ICON_HAMMER: &str = "res://ic_mana_hammer";
const ICON_ERROR: &str = "res://ic_mana_circle_error";
const ICON_CIRCLE_CHECK: &str = "res://ic_mana_circle_check";
const ICON_CIRCLE_X: &str = "res://ic_mana_circle_x";
const ICON_TAG: &str = "res://ic_mana_tag";
const ICON_HEART: &str = "res://ic_mana_heart";
const ICON_ARROW_UP: &str = "res://ic_mana_arrow_small_up";
const ICON_ARROW_DOWN: &str = "res://ic_mana_arrow_small_down";
const ICON_COPY: &str = "res://ic_mana_copy";

// ---------------------------------------------------------------------------
// Building blocks, after Discord's design components Valenced uses.

fn press_on() -> Value {
   templates()
      .button_row
      .props
      .iter()
      .find(|(key, _)| *key == Prop::ON)
      .map_or_else(
         || Value::Arr(vec![text("press")]),
         |(_, value)| value.clone(),
      )
}

/// Makes `tree` answer presses with `press`.
fn pressable(mut tree: Tree, name: &str, press: Press) -> Tree {
   tree.set(Prop::ON, Some(press_on()));
   tree.set(Prop::ROLE, Some(text("button")));
   tree.set(Prop::ACCESSIBILITY_LABEL, Some(text(name)));
   tree.set(
      Prop::ACCESSIBILITY_ID,
      Some(text(&format!("phoenix-{name}"))),
   );
   tree.press = Some(press);
   tree
}

fn icon(uri: &str, size: f64, color: i64) -> Tree {
   node(
      ViewKind::Image,
      vec![
         (Prop::URI, text(uri)),
         (prop!("width"), Value::F64(size)),
         (Prop::HEIGHT, Value::F64(size)),
         (Prop::TINT, Value::I64(color)),
         (prop!("scale"), Value::Str("fit".to_owned())),
      ],
      Vec::new(),
   )
}

/// A row only as wide as what it holds, for the end of another row.
fn inline(gap: f64, kids: Vec<Tree>) -> Tree {
   node(
      ViewKind::View,
      vec![
         (prop!("direction"), Value::Str("row".to_owned())),
         (prop!("align"), Value::Str("center".to_owned())),
         (Prop::GAP, Value::F64(gap)),
      ],
      kids,
   )
}

fn spacer(width: f64) -> Tree {
   node(
      ViewKind::View,
      vec![(prop!("width"), Value::F64(width)), (Prop::HEIGHT, Value::F64(1.0))],
      Vec::new(),
   )
}

fn padded(mut tree: Tree, padding: [f32; 4]) -> Tree {
   tree.set(Prop::PADDING, Some(Value::Rect(padding)));
   tree
}

fn text_fill(value: &str, size: f64, weight: i32, color: i64) -> Tree {
   let mut node = label(value, size, weight, color);
   node.set(prop!("width"), Some(Value::Str("fill".to_owned())));
   node
}

fn centered_text(value: &str, size: f64, weight: i32, color: i64) -> Tree {
   let mut node = text_fill(value, size, weight, color);
   node.set(prop!("textAlign"), Some(Value::Str("center".to_owned())));
   node
}

/// A plain view with the settings rows' surface and rounded corners.
fn surface(kids: Vec<Tree>, padding: f32, gap: f64, radius: f64) -> Tree {
   node(
      ViewKind::View,
      vec![
         (prop!("direction"), Value::Str("column".to_owned())),
         (prop!("width"), Value::Str("fill".to_owned())),
         (prop!("align"), Value::Str("stretch".to_owned())),
         (prop!("background"), Value::I64(template_color(SURFACE))),
         (Prop::RADIUS, Value::F64(radius)),
         (Prop::PADDING, Value::Rect([padding, padding, padding, padding])),
         (Prop::GAP, Value::F64(gap)),
      ],
      kids,
   )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Variant {
   Primary,
   Secondary,
   Destructive,
}

impl Variant {
   fn background(self) -> i64 {
      match self {
         Self::Primary => BLURPLE,
         Self::Secondary => template_color(TRACK),
         Self::Destructive => 0xFFDA_373C,
      }
   }

   fn foreground(self) -> i64 {
      match self {
         Self::Primary | Self::Destructive => WHITE,
         Self::Secondary => Color::Text.argb(),
      }
   }

   /// The hairline around Discord's buttons, as the captured ones draw it.
   fn border(self) -> i64 {
      match self {
         Self::Primary | Self::Destructive => 0x14FF_FFFF,
         Self::Secondary => template_color(0x0A97_979F),
      }
   }
}

fn colored(mut tree: Tree, background: i64) -> Tree {
   tree.set(prop!("background"), Some(Value::I64(background)));
   tree.set(
      prop!("activeBackground"),
      Some(Value::I64(background & 0xCCFF_FFFF)),
   );
   tree
}

/// Discord's Button, laid out like the one captured from its alert
/// (`stack > row > [icon, text]`): 40 high with 21 by 10 of padding across
/// the width, or 32 high when small, 8 of radius and a hairline border, its
/// text 14 semibold on one line.
fn button(
   label_text: &str,
   icon_uri: Option<&str>,
   variant: Variant,
   full: bool,
   press: Press,
) -> Tree {
   let mut kids = Vec::new();
   if let Some(uri) = icon_uri {
      kids.push(icon(uri, 18.0, variant.foreground()));
   }
   let mut text_node = label(label_text, 14.0, 600, variant.foreground());
   text_node.set(Prop::LINE_HEIGHT, Some(Value::F64(18.0)));
   text_node.set(prop!("maxLines"), Some(Value::I32(1)));
   kids.push(text_node);
   let mut row_props = vec![
      (prop!("direction"), Value::Str("row".to_owned())),
      (prop!("align"), Value::Str("center".to_owned())),
      (prop!("justify"), Value::Str("center".to_owned())),
      (Prop::GAP, Value::F64(8.0)),
   ];
   let (min_height, padding) = if full {
      row_props.push((prop!("width"), Value::Str("fill".to_owned())));
      (40.0, [21.0, 10.0, 21.0, 10.0])
   } else {
      (32.0, [12.0, 6.0, 12.0, 6.0])
   };
   let mut props = vec![
      (prop!("minHeight"), Value::F64(min_height)),
      (Prop::PADDING, Value::Rect(padding)),
      (Prop::RADIUS, Value::F64(8.0)),
      (prop!("borderWidth"), Value::F64(1.0)),
      (prop!("borderColor"), Value::I64(variant.border())),
      (prop!("clip"), Value::Bool(true)),
      (prop!("align"), Value::Str("center".to_owned())),
      (prop!("justify"), Value::Str("center".to_owned())),
   ];
   if full {
      props.push((prop!("width"), Value::Str("fill".to_owned())));
   }
   let kind = templates().native.brand_button.node.kind.clone();
   let mut tree = colored(
      node(kind, props, vec![node(ViewKind::View, row_props, kids)]),
      variant.background(),
   );
   press_program(&mut tree, variant);
   pressable(tree, label_text, press)
}

/// A full-width button at Discord's large size, 48 high.
fn large(mut tree: Tree) -> Tree {
   tree.set(prop!("minHeight"), Some(Value::F64(48.0)));
   tree
}

/// Gives a button Discord's press program (captured from an alert's
/// button): its fill springs darker while held, instead of the host's
/// generic highlight.
fn press_program(tree: &mut Tree, variant: Variant) {
   const BUTTON: u32 = 4037;
   let native = &templates().native.brand_button;
   for (key, value) in &native.node.props {
      if [
         prop!("worklet"),
         prop!("viewMotion"),
         prop!("portalSlot"),
         prop!("pressFeedback"),
      ]
      .contains(key)
      {
         tree.set(*key, Some(value.clone()));
      }
   }
   tree.set(prop!("activeBackground"), None);
   tree.src = Some(BUTTON);
   tree.program = Some(native);
   recolor_button(tree, variant);
}

/// Discord's IconButton: a rounded square holding `icon`, with `caption`
/// under it for the large one on the plugin options sheet.
fn icon_button(
   uri: &str,
   name: &str,
   variant: Variant,
   size: f64,
   caption: bool,
   press: Press,
) -> Tree {
   let square = colored(
      node(
         ViewKind::View,
         vec![
            (prop!("width"), Value::F64(size)),
            (Prop::HEIGHT, Value::F64(size)),
            (Prop::RADIUS, Value::F64(size * 0.28)),
            (prop!("align"), Value::Str("center".to_owned())),
            (prop!("justify"), Value::Str("center".to_owned())),
         ],
         vec![icon(uri, size * 0.45, variant.foreground())],
      ),
      variant.background(),
   );
   let mut square = square;
   press_program(&mut square, variant);
   if !caption {
      return pressable(square, name, press);
   }
   let tree = node(
      ViewKind::View,
      vec![
         (prop!("direction"), Value::Str("column".to_owned())),
         (prop!("align"), Value::Str("center".to_owned())),
         (Prop::GAP, Value::F64(8.0)),
      ],
      vec![square, label(name, 14.0, 500, Color::Muted.argb())],
   );
   pressable(tree, name, press)
}

/// The switch of a switch row, alone.
fn switch(on: bool, press: Press) -> Tree {
   let mut row_tree = switch_row(None, "", None, on, press, press);
   let mut wrap = row_tree
      .kids
      .first_mut()
      .and_then(|row| row.kids.pop())
      .unwrap_or_else(|| spacer(0.0));
   // The row's 18 pt lead-in would add to the gap of the row it joins, while
   // Valenced keeps 8 pt between a switch and the button beside it.
   wrap.set(Prop::MARGIN, None);
   wrap
}

fn checkbox(checked: bool) -> Tree {
   let mut props = vec![
      (prop!("width"), Value::F64(28.0)),
      (Prop::HEIGHT, Value::F64(28.0)),
      (Prop::RADIUS, Value::F64(7.0)),
      (prop!("align"), Value::Str("center".to_owned())),
      (prop!("justify"), Value::Str("center".to_owned())),
   ];
   let kids = if checked {
      props.push((prop!("background"), Value::I64(BLURPLE)));
      vec![icon(ICON_CHECK, 18.0, WHITE)]
   } else {
      props.extend([
         (prop!("borderColor"), Value::I64(Color::Muted.argb())),
         (prop!("borderWidth"), Value::F64(2.0)),
      ]);
      Vec::new()
   };
   node(ViewKind::View, props, kids)
}

fn radio(selected: bool) -> Tree {
   let mut props = vec![
      (prop!("width"), Value::F64(28.0)),
      (Prop::HEIGHT, Value::F64(28.0)),
      (Prop::RADIUS, Value::F64(14.0)),
      (prop!("align"), Value::Str("center".to_owned())),
      (prop!("justify"), Value::Str("center".to_owned())),
   ];
   let kids = if selected {
      props.push((prop!("background"), Value::I64(BLURPLE)));
      vec![node(
         ViewKind::View,
         vec![
            (prop!("width"), Value::F64(10.0)),
            (Prop::HEIGHT, Value::F64(10.0)),
            (Prop::RADIUS, Value::F64(5.0)),
            (prop!("background"), Value::I64(WHITE)),
         ],
         Vec::new(),
      )]
   } else {
      props.extend([
         (prop!("borderColor"), Value::I64(Color::Muted.argb())),
         (prop!("borderWidth"), Value::F64(2.0)),
      ]);
      Vec::new()
   };
   node(ViewKind::View, props, kids)
}

/// A settings row (Discord's TableRow): icon, label over a sub-label, and
/// what trails them in place of a switch. Pressable when `press` is set.
fn table_row(
   icon_uri: Option<&str>,
   title: &str,
   subtitle: Option<&str>,
   trailing: Option<Tree>,
   press: Option<Press>,
) -> Tree {
   let mut root = switch_row(icon_uri, title, subtitle, false, Press::Back, Press::Back);
   if let Some(row) = root.kids.first_mut() {
      row.kids.pop();
      if let Some(trailing) = trailing {
         row.kids.push(trailing);
      }
   }
   root.set(Prop::ACCESSIBILITY_CHECKED, None);
   root.press = press;
   if press.is_none() {
      root.set(Prop::ON, None);
      root.set(Prop::ROLE, None);
   }
   root
}

fn danger_row(icon_uri: &str, title: &str, subtitle: Option<&str>, press: Press) -> Tree {
   let mut row = table_row(Some(icon_uri), title, subtitle, None, Some(press));
   let red = Color::Error.argb();
   if let Some(inner) = row.kids.first_mut() {
      if let Some(icon_node) = inner.kids.get_mut(0) {
         icon_node.set(Prop::TINT, Some(Value::I64(red)));
      }
      if let Some(texts) = inner.kids.get_mut(1) {
         for text_node in &mut texts.kids {
            text_node.set(Prop::COLOR, Some(Value::I64(red)));
         }
      }
   }
   row
}

/// A navigation row like Discord's own: icon, label, a muted value and a
/// chevron. `root > row > [icon, label, value, chevron]`
fn nav_row(icon_uri: &str, title: &str, value: &str, press: Press) -> Tree {
   let mut root = button_row(title, icon_uri, Some(press), true);
   if let Some(row) = root.kids.first_mut() {
      let mut value_node = label(value, 16.0, 400, Color::Muted.argb());
      value_node.set(Prop::MARGIN, Some(Value::Rect([0.0, 0.0, 6.0, 0.0])));
      let at = row.kids.len().saturating_sub(1).max(2);
      row.kids.insert(at.min(row.kids.len()), value_node);
   }
   root
}

fn header(title: &str) -> Tree {
   let mut node = Tree::from_template(&templates().header);
   node.set(Prop::TEXT, Some(text(title)));
   node
}

/// Cards under an optional header, which Phoenix's groups would shrink.
fn card_list(title: &str, cards: Vec<Tree>) -> Tree {
   let mut kids = Vec::new();
   if !title.is_empty() {
      kids.push(header(title));
   }
   kids.extend(cards);
   column(12.0, kids)
}

/// `rusty-message-logger` as `Rusty Message Logger`, since Sunbird plugins
/// carry no display name.
pub fn display_name(name: &str) -> String {
   name.split(['-', '_'])
      .filter(|word| !word.is_empty())
      .map(|word| {
         let mut chars = word.chars();
         chars.next().map_or_else(String::new, |first| {
            first.to_uppercase().chain(chars).collect::<String>()
         })
      })
      .collect::<Vec<_>>()
      .join(" ")
}

/// Valenced's search bar with the Filter & Sort button beside it.
fn search_bar(field: Field, draft: &str, filters: FilterPage) -> Tree {
   let mut input = text_field(field, None, "Search", draft, InputKind::Text);
   input.set(prop!("width"), None);
   input.set(prop!("flex"), Some(Value::F64(1.0)));
   let filter = pressable(
      node(
         ViewKind::View,
         vec![
            (prop!("width"), Value::F64(44.0)),
            (Prop::HEIGHT, Value::F64(44.0)),
            (prop!("align"), Value::Str("center".to_owned())),
            (prop!("justify"), Value::Str("center".to_owned())),
         ],
         vec![icon(ICON_FILTERS, 26.0, Color::Text.argb())],
      ),
      "Filter & Sort",
      Press::Show(Overlay::Filters(filters)),
   );
   row(8.0, vec![input, filter])
}

// ---------------------------------------------------------------------------
// Plugin cards.

fn status_icon(plugin: &PluginInfo) -> Option<Tree> {
   if plugin.state.error().is_some() {
      return Some(icon(ICON_ERROR, 20.0, Color::Error.argb()));
   }
   pending_update(&plugin.name).then(|| icon(ICON_RELOAD, 20.0, Color::Accent.argb()))
}

fn pending_update(name: &str) -> bool {
   update::found().is_some_and(|found| found.plugins.iter().any(|other| other == name))
}

/// Valenced's PluginCard: icon and name with what trails them, then the
/// by-line, repository and description indented under the name.
fn plugin_card(
   name: &str,
   byline: Option<&str>,
   repository: Option<&str>,
   description: &str,
   trailing: Vec<Tree>,
   press: Press,
) -> Tree {
   let mut top = vec![
      icon(ICON_PLUGIN, 20.0, Color::Text.argb()),
      grow(label(name, 20.0, 600, Color::Text.argb())),
   ];
   top.extend(trailing);
   let mut info = Vec::new();
   if let Some(byline) = byline {
      info.push(text_fill(byline, 16.0, 500, Color::Muted.argb()));
   }
   if let Some(repository) = repository {
      info.push(row(4.0, vec![
         icon(ICON_GLOBE, 14.0, Color::Muted.argb()),
         grow(label(repository, 14.0, 500, Color::Muted.argb())),
      ]));
   }
   if !description.is_empty() {
      info.push(text_fill(description, 16.0, 500, Color::Text.argb()));
   }
   let mut kids = vec![row(8.0, top)];
   if !info.is_empty() {
      kids.push(padded(column(4.0, info), [28.0, 0.0, 0.0, 0.0]));
   }
   let card = surface(kids, 12.0, 6.0, 16.0);
   pressable(card, name, press)
}

fn installed_card(index: usize, plugin: &PluginInfo) -> Tree {
   let mut trailing = Vec::new();
   trailing.extend(status_icon(plugin));
   if !plugin.settings.is_empty() {
      trailing.push(icon_button(
         ICON_SETTINGS,
         "Settings",
         Variant::Secondary,
         36.0,
         false,
         Press::OpenPlugin(index),
      ));
   }
   if plugin.state.supported() {
      trailing.push(switch(plugin.state.is_on(), Press::Toggle(index)));
   }
   let description = plugin
      .state
      .error()
      .map(|error| format!("Failed: {error}"))
      .or_else(|| plugin.header.description.clone())
      .unwrap_or_default();
   plugin_card(
      &display_name(&plugin.name),
      None,
      None,
      &description,
      trailing,
      Press::Show(Overlay::PluginOptions(index)),
   )
}

fn plugin_matches(plugin: &PluginInfo, filter: PluginFilter) -> bool {
   match filter {
      PluginFilter::Enabled => plugin.state.is_on(),
      PluginFilter::Disabled => !plugin.state.is_on(),
      PluginFilter::Errors => plugin.state.error().is_some(),
      PluginFilter::PendingUpdate => pending_update(&plugin.name),
      PluginFilter::Configurable => plugin.state.supported() || !plugin.settings.is_empty(),
      PluginFilter::Internal => !plugin.installed,
   }
}

fn searched(query: &str, fields: &[&str]) -> bool {
   let query = query.trim().to_lowercase();
   query.is_empty()
      || fields
         .iter()
         .any(|field| field.to_lowercase().contains(&query))
}

// ---------------------------------------------------------------------------
// The Rusty section in Discord's Settings.

pub fn entry_section(plugins: &[PluginInfo]) -> Tree {
   let enabled = plugins.iter().filter(|plugin| plugin.state.is_on()).count();
   section("Rusty", vec![
      nav_row(ICON_RUSTY, "Rusty", update::VERSION, Press::OpenMain),
      nav_row(
         ICON_PLUGIN,
         "Plugins",
         &format!("{enabled} enabled"),
         Press::OpenPlugins,
      ),
      // Valenced's Themes row shows no value, only the chevron.
      button_row("Themes", "res://ic_mana_paint_palette", Some(Press::OpenThemes), true),
   ])
}

// ---------------------------------------------------------------------------
// Pages.

/// Valenced's main page: support card, Rusty, versions, actions, developer.
pub fn main_sections() -> Vec<Tree> {
   let support = surface(
      vec![
         label("Support Rusty", 24.0, 700, Color::Text.argb()),
         text_fill(
            "You can support the development of Rusty by contributing!",
            18.0,
            400,
            Color::Text.argb(),
         ),
         row(12.0, vec![
            button("Contribute", Some(ICON_HEART), Variant::Primary, false, Press::OpenSite),
            grow(spacer(0.0)),
         ]),
      ],
      20.0,
      14.0,
      20.0,
   );
   let hooks = if cfg!(target_os = "ios") {
      "RustyLoader (libphoenix.dylib)"
   } else {
      "RustyLoader (libphoenix.so)"
   };
   let mut sections = updates_section().into_iter().collect::<Vec<_>>();
   sections.extend([
      column(0.0, vec![support]),
      section("Rusty", vec![
         table_row(
            Some(ICON_RUSTY),
            "Rusty",
            Some(&*format!("{} (production)", update::VERSION)),
            None,
            None,
         ),
         table_row(Some(ICON_DOWNLOAD), "Loader", Some(hooks), None, None),
         table_row(
            Some(ICON_PAPER),
            "Source Code",
            Some(update::SITE),
            None,
            Some(Press::OpenSite),
         ),
         table_row(Some(ICON_LINK), "License", Some("EUPL-1.2"), None, None),
         table_row(Some(ICON_GLOBE), "Based on", Some("Sunbird (sunbird.tools)"), None, None),
      ]),
      section("Versions", vec![
         table_row(Some(ICON_CONSOLE), "QuickJS", Some("rquickjs 0.14"), None, None),
         table_row(Some(ICON_PLUGIN), "wasmtime", Some("51.0 (Pulley)"), None, None),
      ]),
      section("Actions", vec![
         table_row(
            Some(ICON_RELOAD),
            "Reload Discord",
            Some(if cfg!(target_os = "android") {
               "Restarts Discord in place."
            } else {
               "Closes Discord; open it again from its icon."
            }),
            None,
            Some(Press::Show(Overlay::ConfirmReload(ReloadFor::Plugins))),
         ),
         table_row(Some(ICON_RELOAD), "Reload Plugins", None, None, Some(Press::ReloadAll)),
         table_row(
            Some(ICON_SHIELD),
            "Enter Recovery Mode",
            Some(
               "Run Rusty with every plugin off for one start. Use if plugins are causing \
                issues.",
            ),
            None,
            Some(Press::EnterRecovery),
         ),
         table_row(
            Some(ICON_CONSOLE),
            "Console",
            Some("Logs and a JavaScript prompt."),
            None,
            Some(Press::OpenConsole),
         ),
      ]),
   ]);
   sections.push(section("Developer", vec![
      table_row(
         Some(ICON_WRENCH),
         "Developer Mode",
         Some(
            "Opens a debug shell on 127.0.0.1:4242 for development. Makes client mod \
             detection easier. Use with caution.",
         ),
         Some(switch(
            phoenix_runtime::remote_shell_enabled(),
            Press::ToggleRemoteShell,
         )),
         Some(Press::ToggleRemoteShell),
      ),
      table_row(
         Some(ICON_HAMMER),
         "Staff Settings",
         Some("Allows accessing Discord's Staff Settings. Relaunch Discord to apply."),
         Some(switch(phoenix_runtime::staff_enabled(), Press::ToggleStaff)),
         Some(Press::ToggleStaff),
      ),
      table_row(
         Some(ICON_CONSOLE),
         "Capture Discord screens",
         Some(
            "While on, records what Discord draws: screens, toasts, menus, dialogs and sheets, \
             so Rusty can copy their native look.",
         ),
         Some(switch(crate::capture::enabled(), Press::ToggleCapture)),
         Some(Press::ToggleCapture),
      ),
      table_row(
         Some(ICON_PAPER),
         "Copy captures",
         Some(&*format!("{} recorded", crate::capture::count())),
         None,
         Some(Press::CopyCaptures),
      ),
      table_row(Some(ICON_TRASH), "Clear captures", None, None, Some(Press::ClearCaptures)),
   ]));
   sections
}

/// Valenced's Plugins page: search, Filter & Sort, one card per plugin.
pub fn plugins_sections(plugins: &[PluginInfo], filters: &Filters, search: &str) -> Vec<Tree> {
   let mut shown = plugins
      .iter()
      .enumerate()
      // Theme plugins live under Manage theme plugins, as on Valenced.
      .filter(|(_, plugin)| !phoenix_runtime::plugin_themes::is_theme_plugin(&plugin.name))
      .filter(|(_, plugin)| {
         let picked = &filters.plugins;
         let passes = picked.is_empty()
            || if filters.match_all {
               picked.iter().all(|filter| plugin_matches(plugin, *filter))
            } else {
               picked.iter().any(|filter| plugin_matches(plugin, *filter))
            };
         passes
            && searched(search, &[
               plugin.name.as_str(),
               display_name(&plugin.name).as_str(),
               plugin.header.description.as_deref().unwrap_or(""),
            ])
      })
      .collect::<Vec<_>>();
   match filters.sort {
      PluginSort::Name => shown.sort_by_key(|(_, plugin)| display_name(&plugin.name)),
      PluginSort::EnabledFirst => {
         shown.sort_by_key(|(_, plugin)| (!plugin.state.is_on(), display_name(&plugin.name)));
      },
   }
   if filters.reverse {
      shown.reverse();
   }
   let cards = if shown.is_empty() {
      vec![centered_text(
         if plugins.is_empty() {
            "No plugins installed. Tap + to browse plugins."
         } else {
            "No plugins match your search and filters."
         },
         16.0,
         500,
         Color::Muted.argb(),
      )]
   } else {
      shown
         .into_iter()
         .map(|(index, plugin)| installed_card(index, plugin))
         .collect()
   };
   vec![
      search_bar(Field::SearchPlugins, search, FilterPage::Plugins),
      card_list("", cards),
      // Room under the last card for the add button.
      spacer_block(72.0),
   ]
}

fn spacer_block(height: f64) -> Tree {
   node(
      ViewKind::View,
      vec![
         (prop!("width"), Value::Str("fill".to_owned())),
         (Prop::HEIGHT, Value::F64(height)),
      ],
      Vec::new(),
   )
}

/// Every listing on Browse: Rusty's catalog, then each repository that is on,
/// by name, the first listing of a name winning.
pub fn listings() -> Vec<(Listed, Listing, String)> {
   let mut listings = Vec::new();
   if let Catalog::Loaded(listed) = update::catalog() {
      for (index, plugin) in listed.into_iter().enumerate() {
         listings.push((plugin, Listing::Catalog(index), "Rusty Plugins".to_owned()));
      }
   }
   for (repo_index, repo) in repos::list().iter().enumerate() {
      if !repos::enabled(&repo.url) {
         continue;
      }
      if let Fetch::Loaded(listed) = &repo.state {
         for (index, plugin) in listed.iter().enumerate() {
            listings.push((plugin.clone(), Listing::Repo(repo_index, index), repo.label()));
         }
      }
   }
   listings.retain(|(plugin, ..)| plugin.platform.supported());
   listings
}

/// The listing `listing` names, with its repository's label.
pub fn listing(listing: Listing) -> Option<(Listed, String)> {
   match listing {
      Listing::Catalog(index) => {
         match update::catalog() {
            Catalog::Loaded(listed) => {
               listed
                  .into_iter()
                  .nth(index)
                  .map(|plugin| (plugin, "Rusty Plugins".to_owned()))
            },
            _ => None,
         }
      },
      Listing::Repo(repo, index) => {
         let repo = repos::list().into_iter().nth(repo)?;
         match &repo.state {
            Fetch::Loaded(listed) => listed.get(index).map(|plugin| (plugin.clone(), repo.label())),
            _ => None,
         }
      },
   }
}

fn listing_description(plugin: &Listed) -> String {
   plugin.warning.as_ref().map_or_else(
      || plugin.description.clone(),
      |warning| format!("{} \u{26A0} {warning}", plugin.description),
   )
}

/// Valenced's Browse Plugins page.
pub fn browse_sections(
   plugins: &[PluginInfo],
   filters: &Filters,
   search: &str,
   kept: &[String],
) -> Vec<Tree> {
   let mut problems = Vec::new();
   let mut loading = matches!(update::catalog(), Catalog::Unfetched | Catalog::Loading);
   if let Catalog::Failed(err) = update::catalog() {
      problems.push(format!("Rusty Plugins: {err}"));
   }
   for repo in repos::list() {
      if !repos::enabled(&repo.url) {
         continue;
      }
      match &repo.state {
         Fetch::Failed(err) => problems.push(format!("{}: {err}", repo.label())),
         Fetch::Unfetched | Fetch::Loading => loading = true,
         Fetch::Loaded(_) => {},
      }
   }
   let mut shown = listings()
      .into_iter()
      // Browse only installs: installed plugins live on the Plugins page,
      // except those installed since Browse opened, to turn them on here.
      .filter(|(plugin, ..)| {
         kept.contains(&plugin.name) || !plugins.iter().any(|other| other.name == plugin.name)
      })
      .filter(|(plugin, listing, _)| {
         let hidden = matches!(listing, Listing::Repo(repo, _)
            if repos::list().get(*repo).is_some_and(|repo| filters.hidden_repos.contains(&repo.url)));
         !hidden
            && searched(search, &[
               plugin.name.as_str(),
               display_name(&plugin.name).as_str(),
               plugin.description.as_str(),
            ])
      })
      .collect::<Vec<_>>();
   shown.sort_by_key(|(plugin, ..)| display_name(&plugin.name));
   shown.dedup_by(|later, earlier| later.0.name == earlier.0.name);
   if filters.browse_reverse {
      shown.reverse();
   }

   let mut cards = Vec::new();
   for problem in problems {
      cards.push(text_fill(
         &format!("Didn't load {problem}"),
         14.0,
         500,
         Color::Error.argb(),
      ));
   }
   if loading {
      cards.push(centered_text("Loading plugins...", 16.0, 500, Color::Muted.argb()));
   }
   for (plugin, listing, repo) in shown {
      let installed = plugins.iter().position(|other| other.name == plugin.name);
      let trailing = match installed.and_then(|index| plugins.get(index).map(|info| (index, info))) {
         Some((index, info)) => {
            let mut trailing = Vec::new();
            if !info.settings.is_empty() {
               trailing.push(icon_button(
                  ICON_SETTINGS,
                  "Settings",
                  Variant::Secondary,
                  36.0,
                  false,
                  Press::OpenPlugin(index),
               ));
            }
            if info.state.supported() {
               trailing.push(switch(info.state.is_on(), Press::Toggle(index)));
            }
            trailing
         },
         None => {
            vec![button(
               "Install",
               Some(ICON_DOWNLOAD),
               Variant::Primary,
               false,
               Press::Show(Overlay::ConfirmInstall(listing)),
            )]
         },
      };
      let press = installed.map_or(Press::Show(Overlay::ListingDetails(listing)), |index| {
         Press::Show(Overlay::PluginOptions(index))
      });
      cards.push(plugin_card(
         &display_name(&plugin.name),
         None,
         Some(repo.as_str()),
         &listing_description(&plugin),
         trailing,
         press,
      ));
   }
   if cards.is_empty() {
      cards.push(centered_text(
         "Every plugin is installed, or none match your search and filters.",
         16.0,
         500,
         Color::Muted.argb(),
      ));
   }
   vec![
      search_bar(Field::SearchBrowse, search, FilterPage::Browse),
      card_list("", cards),
   ]
}

fn last_checked_text() -> String {
   // The running check's step, or what the last one found, as Valenced's
   // "All plugins up to date!".
   if let Some(line) = update::status() {
      return line;
   }
   let Some(at) = update::last_checked() else {
      return "Not checked since Discord started".to_owned();
   };
   let now = std::time::SystemTime::now()
      .duration_since(std::time::UNIX_EPOCH)
      .map_or(at, |now| now.as_secs());
   let ago = now.saturating_sub(at);
   let when = match ago {
      0..60 => "just now".to_owned(),
      60..3600 => format!("{} min ago", ago / 60),
      _ => format!("{} h ago", ago / 3600),
   };
   format!("Last checked: {when}")
}

/// Valenced's "View updates" row, while the last check found any.
fn pending_updates_row() -> Option<Tree> {
   let found = update::found()?;
   let count = found.plugins.len() + usize::from(found.loader.is_some());
   (count > 0).then(|| {
      nav_row(
         ICON_DOWNLOAD,
         "View updates",
         &format!("{count} update{} available", if count == 1 { "" } else { "s" }),
         Press::Show(Overlay::Updates),
      )
   })
}

/// Valenced's note under Updates when some plugins are kept at their version.
fn paused_note() -> Tree {
   let paused = phoenix_runtime::plugins()
      .iter()
      .filter(|plugin| repos::held(&plugin.name))
      .count();
   if paused == 0 {
      return spacer_block(0.0);
   }
   text_fill(
      &format!(
         "Updates are paused for {paused} plugin{}.",
         if paused == 1 { "" } else { "s" }
      ),
      14.0,
      500,
      Color::Muted.argb(),
   )
}

/// The updates the last check found, with Update all.
fn updates_sheet() -> Tree {
   let found = update::found();
   let mut rows = Vec::new();
   if let Some(found) = &found {
      if let Some(version) = &found.loader {
         rows.push(table_row(Some(ICON_RUSTY), "Rusty", Some(&**version), None, None));
      }
      for name in &found.plugins {
         rows.push(table_row(Some(ICON_PLUGIN), &display_name(name), None, None, None));
      }
   }
   if rows.is_empty() {
      return sheet(vec![
         sheet_title("Updates"),
         centered_text("All plugins up to date!", 16.0, 500, Color::Muted.argb()),
      ]);
   }
   sheet(vec![
      sheet_title("Updates"),
      button("Update all", Some(ICON_DOWNLOAD), Variant::Primary, true, Press::ApplyUpdate),
      section("", rows),
   ])
}

/// Valenced's Advanced page: add a repository, the repositories, updates.
pub fn advanced_sections(repo_draft: &str, install_draft: &str) -> Vec<Tree> {
   let mut add = button(
      "Add repository",
      None,
      Variant::Primary,
      true,
      Press::AddRepo,
   );
   if repo_draft.trim().is_empty() {
      add.set(prop!("opacity"), Some(Value::F64(0.5)));
   }
   let mut repo_rows = vec![table_row(
      Some(ICON_LOCK),
      "Rusty",
      Some("Plugins built into Rusty."),
      None,
      None,
   )];
   for (index, repo) in repos::list().iter().enumerate() {
      let detail = match &repo.state {
         Fetch::Loaded(listed) if listed.len() == 1 => "1 plugin".to_owned(),
         Fetch::Loaded(listed) => format!("{} plugins", listed.len()),
         Fetch::Failed(_) => "Didn't load".to_owned(),
         Fetch::Unfetched | Fetch::Loading => "Loading...".to_owned(),
      };
      let trailing = inline(8.0, vec![
         icon_button(
            ICON_MORE,
            "More",
            Variant::Secondary,
            32.0,
            false,
            Press::Show(Overlay::RepoOptions(index)),
         ),
         switch(repos::enabled(&repo.url), Press::ToggleRepo(index)),
      ]);
      let mut row_tree = table_row(Some(ICON_GLOBE), &repo.label(), Some(&*detail), None, None);
      if let Some(inner) = row_tree.kids.first_mut() {
         inner.kids.push(trailing);
      }
      repo_rows.push(row_tree);
   }
   vec![
      column(12.0, vec![
         header("Repository URL"),
         text_field(
            Field::AddRepo,
            None,
            "https://plugins.local/index.json",
            repo_draft,
            InputKind::Text,
         ),
         add,
      ]),
      section("Repositories", repo_rows),
      section("Updates", vec![
         table_row(
            None,
            "Update plugins automatically",
            Some("Check repositories and apply plugin updates after startup."),
            Some(switch(update::auto_update(), Press::ToggleAutoUpdate)),
            Some(Press::ToggleAutoUpdate),
         ),
         table_row(
            Some(ICON_RELOAD),
            "Check for updates",
            Some(&*last_checked_text()),
            None,
            Some(Press::CheckUpdates),
         ),
         table_row(
            Some(ICON_GLOBE),
            "Refresh repositories",
            None,
            None,
            Some(Press::RefreshRepos),
         ),
      ]
      .into_iter()
      .chain(pending_updates_row())
      .collect()),
      paused_note(),
      section("Install", vec![
         text_field(
            Field::Install,
            Some(ICON_LINK),
            "https://example.com/plugin.js",
            install_draft,
            InputKind::Text,
         ),
         table_row(
            Some(ICON_DOWNLOAD),
            "Install from file",
            Some("A .zip, .js or .wasm plugin"),
            None,
            Some(Press::PickFile),
         ),
      ]),
      section("Advanced", vec![table_row(
         Some(ICON_GLOBE),
         "Restore default repository",
         None,
         None,
         Some(Press::RestoreRepo),
      )]),
   ]
}

// ---------------------------------------------------------------------------
// Sheets and dialogs.

/// A Discord bottom sheet holding `kids`, closed by swiping it away.
fn sheet(kids: Vec<Tree>) -> Tree {
   let mut root = Tree::from_template(&templates().sheet);
   root.press = Some(Press::CloseOverlay);
   // `sheet > scroll > padding > column`
   let content = root
      .kids
      .first_mut()
      .and_then(|scroll| scroll.kids.first_mut())
      .and_then(|padding| padding.kids.first_mut());
   if let Some(content) = content {
      content.kids = kids;
   } else {
      root.kids = vec![column(24.0, kids)];
   }
   root
}

/// Discord's alert button colors for `variant`: its fill at rest and while
/// pressed, which its press program springs between.
const fn press_colors(variant: Variant) -> (i64, i64) {
   match variant {
      Variant::Primary => (0xFF58_65F2, 0xFF3A_48A3),
      Variant::Destructive => (0xFFDA_373C, 0xFFA1_2828),
      Variant::Secondary => (0x1F97_979F, 0x3397_979F),
   }
}

/// Puts `variant`'s colors into a captured button's fill and press program.
fn recolor_button(tree: &mut Tree, variant: Variant) {
   let (rest, pressed) = press_colors(variant);
   let (brand_rest, brand_pressed) = press_colors(Variant::Primary);
   let bits = |color: i64| u32::try_from(color).unwrap_or_default().cast_signed();
   for (key, value) in &mut tree.props {
      if *key == prop!("background") {
         *value = Value::I64(rest);
      } else if *key == prop!("worklet")
         && let Value::Words(words) = value
      {
         for word in words {
            if *word == bits(brand_rest) {
               *word = bits(rest);
            } else if *word == bits(brand_pressed) {
               *word = bits(pressed);
            }
         }
      }
   }
}

/// One of an alert's buttons: Discord's own, with the press program that
/// darkens it while held, captured from Phoenix iOS.
fn alert_button(text_value: &str, variant: Variant, press: Press) -> Tree {
   let natives = &templates().native;
   let (native, label_src) = match variant {
      Variant::Secondary => (&natives.secondary_button, 4042),
      Variant::Primary | Variant::Destructive => (&natives.brand_button, 4039),
   };
   let mut tree = Tree::native(native);
   if variant == Variant::Destructive {
      recolor_button(&mut tree, variant);
   }
   tree.set(Prop::ACCESSIBILITY_LABEL, Some(text(text_value)));
   tree.set(Prop::ACCESSIBILITY_ID, None);
   if let Some(label_node) = tree.find(label_src) {
      label_node.set(Prop::TEXT, Some(text(text_value)));
   }
   tree.press = Some(press);
   tree
}

/// Discord's own alert, captured from Phoenix iOS ("Delete Message") with
/// its motion: the blurred scrim fades in, the card springs up into place,
/// and both run their exit when the alert closes.
fn alert(title: &str, content: Vec<Tree>, actions: Vec<Tree>) -> Tree {
   const SCRIM: u32 = 4022;
   const DISMISS: u32 = 4023;
   const HEADER: u32 = 4031;
   const TITLE: u32 = 4032;
   const ACTIONS: u32 = 4036;
   let mut modal = Tree::native(&templates().native.alert);
   if let Some(header) = modal.find(HEADER) {
      let mut kids = header
         .kids
         .drain(..)
         .filter(|kid| kid.src == Some(TITLE))
         .collect::<Vec<_>>();
      if let Some(title_node) = kids.first_mut() {
         title_node.set(Prop::TEXT, Some(text(title)));
         title_node.set(Prop::ACCESSIBILITY_LABEL, Some(text(title)));
      }
      kids.extend(content);
      header.kids = kids;
   }
   if let Some(buttons) = modal.find(ACTIONS) {
      buttons.kids = actions;
   }
   for src in [SCRIM, DISMISS] {
      if let Some(scrim) = modal.find(src) {
         scrim.press = Some(Press::CloseOverlay);
      }
   }
   modal.press = Some(Press::CloseOverlay);
   modal
}

/// One entry of an action sheet: icon, label, whether it is destructive, and
/// what pressing it does.
struct SheetItem<'a> {
   icon:   &'a str,
   label:  &'a str,
   danger: bool,
   press:  Press,
}

/// Valenced's repository menu.
fn repo_options_sheet(index: usize, label_text: &str, count: usize) -> Tree {
   let mut moves = Vec::new();
   if index > 0 {
      moves.push(SheetItem {
         icon:   ICON_ARROW_UP,
         label:  "Move up",
         danger: false,
         press:  Press::MoveRepo(index, true),
      });
   }
   if index + 1 < count {
      moves.push(SheetItem {
         icon:   ICON_ARROW_DOWN,
         label:  "Move down",
         danger: false,
         press:  Press::MoveRepo(index, false),
      });
   }
   let mut groups = Vec::new();
   if !moves.is_empty() {
      groups.push(moves);
   }
   groups.push(vec![
      SheetItem {
         icon:   ICON_RELOAD,
         label:  "Refresh",
         danger: false,
         press:  Press::RefreshRepo(index),
      },
      SheetItem {
         icon:   ICON_COPY,
         label:  "Copy URL",
         danger: false,
         press:  Press::CopyRepoUrl(index),
      },
      SheetItem {
         icon:   ICON_TRASH,
         label:  "Remove",
         danger: true,
         press:  Press::Show(Overlay::ConfirmRemoveRepo(index)),
      },
   ]);
   context_menu(label_text, groups)
}

/// Valenced's context menu: a floating card with the title over groups of
/// rows, the groups split by a thicker band. It opens on Discord's alert, so
/// it fades and springs in and out like one.
fn context_menu(title: &str, groups: Vec<Vec<SheetItem<'_>>>) -> Tree {
   const CARD: u32 = 4028;
   const CONTENT: u32 = 4030;
   const TEXT: i64 = 4_294_704_123;
   const DANGER: i64 = 4_294_475_386;
   const DIVIDER: i64 = 530_028_447;
   const BAND: i64 = 0x3300_0000;
   let line = |height: f64, color: i64, inset: f32| {
      node(
         ViewKind::View,
         vec![
            (Prop::PADDING, Value::Rect([inset, 0.0, 0.0, 0.0])),
            (prop!("width"), Value::Str("fill".to_owned())),
            (Prop::HEIGHT, Value::F64(height)),
         ],
         vec![node(
            ViewKind::View,
            vec![
               (prop!("width"), Value::Str("fill".to_owned())),
               (Prop::HEIGHT, Value::F64(height)),
               (prop!("background"), Value::I64(color)),
            ],
            Vec::new(),
         )],
      )
   };
   let mut heading = label(title, 16.0, 700, TEXT);
   heading.set(prop!("maxLines"), Some(Value::I32(1)));
   let mut kids = vec![node(
      ViewKind::View,
      vec![
         (prop!("direction"), Value::Str("row".to_owned())),
         (Prop::PADDING, Value::Rect([16.0, 14.0, 16.0, 14.0])),
         (prop!("width"), Value::Str("fill".to_owned())),
      ],
      vec![heading],
   )];
   for items in groups {
      kids.push(line(6.0, BAND, 0.0));
      for (at, item) in items.into_iter().enumerate() {
         if at > 0 {
            kids.push(line(1.0, DIVIDER, 0.0));
         }
         let color = if item.danger { DANGER } else { TEXT };
         let mut glyph = icon(item.icon, 20.0, color);
         glyph.set(Prop::MARGIN, Some(Value::Rect([0.0, 0.0, 14.0, 0.0])));
         let row_node = node(
            ViewKind::View,
            vec![
               (prop!("direction"), Value::Str("row".to_owned())),
               (Prop::PADDING, Value::Rect([16.0, 12.0, 16.0, 12.0])),
               (prop!("width"), Value::Str("fill".to_owned())),
               (prop!("minHeight"), Value::F64(50.0)),
               (prop!("align"), Value::Str("center".to_owned())),
               (prop!("activeBackground"), Value::I64(template_color(0xFF2E_2E35))),
            ],
            vec![glyph, grow(label(item.label, 16.0, 500, color))],
         );
         kids.push(pressable(row_node, item.label, item.press));
      }
   }
   let mut menu = alert("", Vec::new(), Vec::new());
   if let Some(card) = menu.find(CARD) {
      card.set(prop!("maxWidth"), Some(Value::F64(280.0)));
      card.set(Prop::RADIUS, Some(Value::F64(16.0)));
      card.set(Prop::PADDING, None);
   }
   if let Some(content) = menu.find(CONTENT) {
      content.set(Prop::PADDING, None);
      content.set(Prop::GAP, None);
      content.set(prop!("align"), Some(Value::Str("stretch".to_owned())));
      content.kids = kids;
   }
   menu
}

fn confirm_text(lead: &str, strong: &str, tail: &str) -> Tree {
   centered_text(&format!("{lead}{strong}{tail}"), 16.0, 500, 4_293_914_609)
}

fn sheet_title(title: &str) -> Tree {
   centered_text(title, 20.0, 700, Color::Text.argb())
}

fn check_row(
   icon_uri: Option<&str>,
   title: &str,
   subtitle: Option<&str>,
   checked: bool,
   press: Press,
) -> Tree {
   table_row(icon_uri, title, subtitle, Some(checkbox(checked)), Some(press))
}

fn radio_row(icon_uri: Option<&str>, title: &str, selected: bool, press: Press) -> Tree {
   table_row(icon_uri, title, None, Some(radio(selected)), Some(press))
}

fn switch_table_row(title: &str, subtitle: Option<&str>, on: bool, press: Press) -> Tree {
   table_row(None, title, subtitle, Some(switch(on, press)), Some(press))
}

fn plugin_filters_sheet(filters: &Filters) -> Tree {
   let checked = |filter| filters.plugins.contains(&filter);
   let rows = [
      (PluginFilter::Enabled, ICON_CIRCLE_CHECK, "Enabled", None),
      (PluginFilter::Disabled, ICON_CIRCLE_X, "Disabled", None),
      (PluginFilter::Errors, ICON_ERROR, "Has Errors", None),
      (PluginFilter::PendingUpdate, ICON_RELOAD, "Pending Update", None),
      (
         PluginFilter::Configurable,
         ICON_SETTINGS,
         "Configurable",
         Some("Can be toggled or have settings that can be configured."),
      ),
      (PluginFilter::Internal, ICON_RUSTY, "Internal", Some("Included with Rusty.")),
   ]
   .into_iter()
   .map(|(filter, icon_uri, title, subtitle)| {
      check_row(
         Some(icon_uri),
         title,
         subtitle,
         checked(filter),
         Press::ToggleFilter(filter),
      )
   })
   .collect();
   sheet(vec![
      sheet_title("Filter & Sort"),
      section("Filter by", rows),
      section("", vec![switch_table_row(
         "Match all",
         Some("Plugins must match all selected filters to show up."),
         filters.match_all,
         Press::ToggleMatchAll,
      )]),
      section("Sort by", vec![
         radio_row(
            Some(ICON_ID),
            "Name",
            filters.sort == PluginSort::Name,
            Press::Sort(PluginSort::Name),
         ),
         radio_row(
            Some(ICON_CIRCLE_CHECK),
            "Enabled first",
            filters.sort == PluginSort::EnabledFirst,
            Press::Sort(PluginSort::EnabledFirst),
         ),
      ]),
      section("", vec![switch_table_row(
         "Reverse results",
         None,
         filters.reverse,
         Press::ToggleReverse(FilterPage::Plugins),
      )]),
   ])
}

fn browse_filters_sheet(filters: &Filters) -> Tree {
   let mut repo_rows = Vec::new();
   if matches!(update::catalog(), Catalog::Loaded(ref listed) if !listed.is_empty()) {
      repo_rows.push(check_row(None, "Rusty Plugins", Some(update::SITE), true, Press::Measure));
   }
   for (index, repo) in repos::list().iter().enumerate() {
      if !repos::enabled(&repo.url) {
         continue;
      }
      repo_rows.push(check_row(
         None,
         &repo.label(),
         Some(&*repo.url),
         !filters.hidden_repos.contains(&repo.url),
         Press::ToggleRepoFilter(index),
      ));
   }
   sheet(vec![
      sheet_title("Filter & Sort"),
      section("Filter by Repositories", repo_rows),
      section("Sort by", vec![radio_row(Some(ICON_ID), "Name (A-Z)", true, Press::Measure)]),
      section("", vec![switch_table_row(
         "Reverse results",
         None,
         filters.browse_reverse,
         Press::ToggleReverse(FilterPage::Browse),
      )]),
   ])
}

fn status_text(plugin: &PluginInfo) -> String {
   let mut parts = Vec::new();
   match &plugin.state {
      PluginState::On => parts.push("Enabled, Started".to_owned()),
      PluginState::Off => parts.push("Disabled".to_owned()),
      PluginState::Failed(error) => parts.push(format!("Failed: {error}")),
      PluginState::Unsupported { .. } => parts.push("Unsupported on this device".to_owned()),
   }
   if pending_update(&plugin.name) {
      parts.push("Pending Update".to_owned());
   }
   if phoenix_runtime::safe_mode() {
      parts.push("Recovery Mode".to_owned());
   }
   parts.join(", ")
}

/// Valenced's plugin options sheet.
fn plugin_options_sheet(index: usize, plugin: &PluginInfo) -> Tree {
   let name = display_name(&plugin.name);
   let byline = match (&plugin.header.author, &plugin.header.version) {
      (Some(author), Some(version)) => Some(format!("by {author} \u{2022} {version}")),
      (Some(author), None) => Some(format!("by {author}")),
      (None, Some(version)) => Some(version.clone()),
      (None, None) => None,
   };
   let mut info_trailing = Vec::new();
   info_trailing.extend(status_icon(plugin));
   if plugin.state.supported() {
      info_trailing.push(switch(plugin.state.is_on(), Press::Toggle(index)));
   }
   let mut top = vec![
      icon(ICON_PLUGIN, 20.0, Color::Text.argb()),
      grow(label(&name, 20.0, 600, Color::Text.argb())),
   ];
   top.extend(info_trailing);
   let mut info = Vec::new();
   if let Some(byline) = &byline {
      let mut line = text_fill(byline, 16.0, 500, Color::Muted.argb());
      if plugin.header.author.is_some() {
         line = pressable(line, "Authors", Press::Show(Overlay::Authors(AuthorsOf::Plugin(index))));
      }
      info.push(line);
   }
   if let Some(description) = &plugin.header.description {
      info.push(text_fill(description, 16.0, 500, Color::Text.argb()));
   }
   let info_block = column(6.0, vec![
      row(8.0, top),
      padded(column(4.0, info), [28.0, 0.0, 0.0, 0.0]),
   ]);

   let mut actions = Vec::new();
   if !plugin.settings.is_empty() {
      actions.push(icon_button(
         ICON_SETTINGS,
         "Settings",
         Variant::Secondary,
         56.0,
         true,
         Press::OpenPlugin(index),
      ));
   }
   if plugin.state.supported() {
      let running = plugin.state.is_on();
      actions.push(icon_button(
         if running { ICON_STOP } else { ICON_PLAY },
         if running { "Stop" } else { "Start" },
         Variant::Secondary,
         56.0,
         true,
         Press::Toggle(index),
      ));
   }
   actions.push(icon_button(
      ICON_CLEAR,
      "Clear Data",
      Variant::Secondary,
      56.0,
      true,
      Press::Show(Overlay::ConfirmClearData(index)),
   ));
   if plugin.installed {
      actions.push(icon_button(
         ICON_TRASH,
         "Uninstall",
         Variant::Destructive,
         56.0,
         true,
         Press::Show(Overlay::ConfirmUninstall(index)),
      ));
   }
   // One equal column per button, like Valenced's space-around row.
   let actions = actions
      .into_iter()
      .map(|action| {
         node(
            ViewKind::View,
            vec![
               (prop!("direction"), Value::Str("column".to_owned())),
               (prop!("align"), Value::Str("center".to_owned())),
               (prop!("flex"), Value::F64(1.0)),
            ],
            vec![action],
         )
      })
      .collect();
   let actions_row = padded(row(0.0, actions), [0.0, 16.0, 0.0, 16.0]);

   let mut errors = Vec::new();
   if let Some(error) = plugin.state.error() {
      errors.push(section("", vec![danger_row(
         ICON_ERROR,
         "Errors",
         Some(&*format!("{error}. Tap to copy.")),
         Press::CopyId(index),
      )]));
   }

   let repository = repos::sources()
      .get(&plugin.name)
      .map(|url| format!("{} ({url})", repos::label(url)))
      .unwrap_or_else(|| {
         if plugin.installed {
            "A file, a link or Rusty's catalog".to_owned()
         } else {
            "Built into Rusty".to_owned()
         }
      });
   let mut updates = Vec::new();
   if plugin.installed {
      updates.push(table_row(
         Some(ICON_RELOAD),
         "Allow updates",
         repos::held(&plugin.name)
            .then_some("Kept at its installed version until you allow updates again."),
         Some(switch(!repos::held(&plugin.name), Press::ToggleHeld(index))),
         Some(Press::ToggleHeld(index)),
      ));
   }
   updates.push(table_row(Some(ICON_GLOBE), "Repository", Some(&*repository), None, None));
   updates.push(table_row(
      Some(ICON_TAG),
      "Version",
      Some(plugin.header.version.as_deref().unwrap_or("-")),
      None,
      None,
   ));

   let permissions = if plugin.permissions.is_empty() {
      "Its own settings and storage only".to_owned()
   } else {
      plugin
         .permissions
         .iter()
         .map(|permission| permission.label())
         .collect::<Vec<_>>()
         .join(", ")
   };
   let advanced = vec![
      table_row(Some(ICON_ID), "ID", Some(&*plugin.name), None, Some(Press::CopyId(index))),
      table_row(Some(ICON_INFO), "Status", Some(&*status_text(plugin)), None, None),
      table_row(Some(ICON_FLAG), "Permissions", Some(&*permissions), None, None),
   ];

   let mut kids = vec![padded(info_block, [0.0, 8.0, 0.0, 0.0]), actions_row];
   kids.extend(errors);
   kids.push(section("Updates", updates));
   kids.push(section("Advanced", advanced));
   sheet(kids)
}

fn install_alert(listing: Listing) -> Option<Tree> {
   let (plugin, repo) = self::listing(listing)?;
   let name = display_name(&plugin.name);
   let mut card_kids = vec![row(8.0, vec![
      icon(ICON_PLUGIN, 20.0, Color::Text.argb()),
      grow(label(&name, 20.0, 600, Color::Text.argb())),
   ])];
   let mut info = vec![row(4.0, vec![
      icon(ICON_GLOBE, 16.0, Color::Muted.argb()),
      grow(label(&repo, 16.0, 500, Color::Muted.argb())),
   ])];
   let description = listing_description(&plugin);
   if !description.is_empty() {
      info.push(text_fill(&description, 17.0, 500, Color::Text.argb()));
   }
   card_kids.push(padded(column(6.0, info), [28.0, 0.0, 0.0, 0.0]));
   let mut card = surface(card_kids, 16.0, 8.0, 20.0);
   card.set(
      prop!("background"),
      Some(Value::I64(template_color(0xFF2B_2B31))),
   );
   Some(alert(&format!("Install {name}?"), vec![card], vec![
      alert_button(
         "Install",
         Variant::Primary,
         Press::Confirm(Overlay::ConfirmInstall(listing)),
      ),
      alert_button("Cancel", Variant::Secondary, Press::CloseOverlay),
   ]))
}

/// Valenced's install options sheet: what a listing is, and Install.
fn listing_sheet(listing: Listing) -> Option<Tree> {
   let (plugin, repo) = self::listing(listing)?;
   let name = display_name(&plugin.name);
   let mut info = vec![row(4.0, vec![
      icon(ICON_GLOBE, 14.0, Color::Muted.argb()),
      grow(label(&repo, 14.0, 500, Color::Muted.argb())),
   ])];
   if !plugin.authors.is_empty() {
      info.push(pressable(
         text_fill(&format!("by {}", byline_names(&plugin.authors)), 14.0, 500, Color::Muted.argb()),
         "Authors",
         Press::Show(Overlay::Authors(AuthorsOf::Listing(listing))),
      ));
   }
   let description = listing_description(&plugin);
   if !description.is_empty() {
      info.push(text_fill(&description, 16.0, 500, Color::Text.argb()));
   }
   let info_block = column(6.0, vec![
      row(8.0, vec![
         icon(ICON_PLUGIN, 20.0, Color::Text.argb()),
         grow(label(&name, 20.0, 600, Color::Text.argb())),
      ]),
      padded(column(4.0, info), [28.0, 0.0, 0.0, 0.0]),
      // Valenced's small Install under the plugin's info, which asks first.
      padded(
         inline(8.0, vec![button(
            "Install",
            Some(ICON_DOWNLOAD),
            Variant::Primary,
            false,
            Press::Show(Overlay::ConfirmInstall(listing)),
         )]),
         [28.0, 4.0, 0.0, 0.0],
      ),
   ]);
   // Valenced's version picker: any version the repository still serves.
   let versions = plugin
      .versions
      .iter()
      .enumerate()
      .filter_map(|(at, (version, _))| {
         let at = u16::try_from(at).ok()?;
         let current = plugin.version.as_deref() == Some(version.as_str());
         Some(table_row(
            Some(ICON_TAG),
            version,
            current.then_some("Latest"),
            None,
            Some(Press::Show(Overlay::ConfirmVersion(listing, at))),
         ))
      })
      .collect::<Vec<_>>();
   let format = match plugin.format {
      update::Format::Js => "JavaScript",
      update::Format::Wasm => "WebAssembly",
   };
   let mut details = vec![
      table_row(Some(ICON_GLOBE), "Repository", Some(&*repo), None, None),
      table_row(Some(ICON_ID), "ID", Some(&*plugin.name), None, None),
      table_row(Some(ICON_TAG), "Format", Some(format), None, None),
   ];
   if let Some(warning) = &plugin.warning {
      details.push(table_row(Some(ICON_ERROR), "Warning", Some(&**warning), None, None));
   }
   if let Some(version) = &plugin.version {
      details.push(table_row(Some(ICON_TAG), "Version", Some(&**version), None, None));
   }
   let mut kids = vec![
      padded(info_block, [0.0, 8.0, 0.0, 0.0]),
      section("Details", details),
   ];
   if versions.len() > 1 {
      kids.push(section("Versions", versions));
   }
   Some(sheet(kids))
}

/// As many names as read well, like Valenced's author button: `You, Someone
/// Else, 2 contributors`.
fn byline_names(people: &[Person]) -> String {
   const SHOWN: usize = 2;
   let mut names = people
      .iter()
      .take(SHOWN)
      .map(|person| person.name.clone())
      .collect::<Vec<_>>();
   let more = people.len().saturating_sub(SHOWN);
   if more > 0 {
      names.push(format!("{more} contributor{}", if more == 1 { "" } else { "s" }));
   }
   names.join(", ")
}

/// The people `of` names: a listing's author and contributors, or an
/// installed plugin's author.
pub fn people_of(of: AuthorsOf, plugins: &[PluginInfo]) -> Vec<Person> {
   match of {
      AuthorsOf::Listing(listing) => listing_people(listing),
      AuthorsOf::Plugin(index) => {
         plugins
            .get(index)
            .and_then(|plugin| plugin.header.author.as_deref())
            .map(|author| vec![Person::parse(author)])
            .unwrap_or_default()
      },
   }
}

fn listing_people(listing: Listing) -> Vec<Person> {
   self::listing(listing).map(|(item, _)| item.authors).unwrap_or_default()
}

/// Valenced's contributor sheet: each person with their Discord profiles
/// and links, which open on tap.
fn authors_sheet(of: AuthorsOf, people: &[Person]) -> Option<Tree> {
   if people.is_empty() {
      return None;
   }
   let sections = people
      .iter()
      .enumerate()
      .filter_map(|(at, person)| {
         let at = u8::try_from(at).ok()?;
         let mut rows = Vec::new();
         for (contact, id) in person.discord.iter().enumerate() {
            let contact = u8::try_from(contact).ok()?;
            rows.push(table_row(
               Some(ICON_ID),
               "Discord profile",
               Some(id.as_str()),
               None,
               Some(Press::OpenAuthor(of, at, contact)),
            ));
         }
         for (offset, (url, label_text)) in person.links.iter().enumerate() {
            let contact = u8::try_from(person.discord.len() + offset).ok()?;
            rows.push(table_row(
               Some(ICON_LINK),
               label_text.as_deref().unwrap_or(url.as_str()),
               label_text.as_ref().map(|_| url.as_str()),
               None,
               Some(Press::OpenAuthor(of, at, contact)),
            ));
         }
         if rows.is_empty() {
            rows.push(table_row(Some(ICON_INFO), "No contacts listed", None, None, None));
         }
         Some(section(&person.name, rows))
      })
      .collect();
   Some(sheet(sections))
}

/// The sheet or dialog `overlay` shows, if what it names still exists.
pub fn overlay(overlay: Overlay, plugins: &[PluginInfo], filters: &Filters) -> Option<Tree> {
   let plugin = |index: usize| plugins.get(index);
   match overlay {
      Overlay::PluginOptions(index) => {
         plugin(index).map(|info| plugin_options_sheet(index, info))
      },
      Overlay::ListingDetails(listing) => listing_sheet(listing),
      Overlay::Filters(FilterPage::Plugins) => Some(plugin_filters_sheet(filters)),
      Overlay::Filters(FilterPage::Browse) => Some(browse_filters_sheet(filters)),
      Overlay::ConfirmInstall(listing) => install_alert(listing),
      Overlay::ConfirmUninstall(index) => {
         plugin(index).map(|info| {
            let name = display_name(&info.name);
            alert(
               &format!("Uninstall {name}?"),
               vec![confirm_text("Are you sure you want to uninstall ", &name, "?")],
               vec![
                  alert_button("Uninstall", Variant::Destructive, Press::Confirm(overlay)),
                  alert_button("Cancel", Variant::Secondary, Press::CloseOverlay),
               ],
            )
         })
      },
      Overlay::ConfirmClearData(index) => {
         plugin(index).map(|info| {
            let name = display_name(&info.name);
            alert(
               "Clear plugin data?",
               vec![confirm_text(
                  "This deletes everything ",
                  &name,
                  " saved and restarts it. This can't be undone.",
               )],
               vec![
                  alert_button("Clear", Variant::Destructive, Press::Confirm(overlay)),
                  alert_button("Cancel", Variant::Secondary, Press::CloseOverlay),
               ],
            )
         })
      },
      Overlay::Updates => Some(updates_sheet()),
      Overlay::RepoOptions(index) => {
         let list = repos::list();
         list.get(index)
            .map(|repo| repo_options_sheet(index, &repo.label(), list.len()))
      },
      Overlay::Authors(of) => authors_sheet(of, &people_of(of, plugins)),
      Overlay::ConfirmUnsafe(listing) => {
         let (item, _) = self::listing(listing)?;
         let name = display_name(&item.name);
         let why = super::BLOCKED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
         Some(alert(
            &format!("{name} looks unsafe"),
            vec![text_fill(
               &format!(
                  "Rusty's plugin scanner found that it {why}. Install it only if you trust                    who made it."
               ),
               16.0,
               500,
               Color::Muted.argb(),
            )],
            vec![
               alert_button("Install anyway", Variant::Destructive, Press::Confirm(overlay)),
               alert_button("Cancel", Variant::Secondary, Press::CloseOverlay),
            ],
         ))
      },
      Overlay::ConfirmVersion(listing, at) => {
         let (item, _) = self::listing(listing)?;
         let (version, _) = item.versions.get(usize::from(at))?;
         let name = display_name(&item.name);
         let older = item.version.as_deref() != Some(version.as_str());
         let note = if older {
            "It stays at this version until you let it update again."
         } else {
            "It updates again from here on."
         };
         Some(alert(
            &format!("Install {name} {version}?"),
            vec![text_fill(note, 16.0, 500, Color::Muted.argb())],
            vec![
               alert_button("Install", Variant::Primary, Press::Confirm(overlay)),
               alert_button("Cancel", Variant::Secondary, Press::CloseOverlay),
            ],
         ))
      },
      Overlay::ConfirmReload(reason) => {
         let what = match reason {
            ReloadFor::Colors => "The new colors reach every screen",
            ReloadFor::Icons => "The new icons reach every screen",
            ReloadFor::Font => "The new font reaches every screen",
            ReloadFor::Theming => "Theme changes reach every screen",
            ReloadFor::Plugins => "Discord and every plugin start fresh",
         };
         let when = if reason == ReloadFor::Plugins { "." } else { " once Discord reloads." };
         let how = if cfg!(target_os = "android") {
            format!("{when} Reload now?")
         } else {
            format!("{when} Discord closes now, open it again from its icon.")
         };
         Some(alert(
            "Reload Discord?",
            vec![confirm_text(what, "", &how)],
            vec![
               alert_button("Reload", Variant::Primary, Press::Confirm(overlay)),
               alert_button("Later", Variant::Secondary, Press::CloseOverlay),
            ],
         ))
      },
      Overlay::ConfirmRemoveRepo(index) => {
         repos::list().get(index).map(|repo| {
            alert(
               "Remove repository?",
               vec![confirm_text(
                  "Plugins installed from ",
                  &repo.label(),
                  " stay installed but won't update.",
               )],
               vec![
                  alert_button("Remove", Variant::Destructive, Press::Confirm(overlay)),
                  alert_button("Cancel", Variant::Secondary, Press::CloseOverlay),
               ],
            )
         })
      },
   }
}

/// The add button at the Plugins page's bottom right, opening Browse.
pub fn add_button() -> Tree {
   let mut fab = colored(
      node(
         ViewKind::View,
         vec![
            (prop!("absolute"), Value::Bool(true)),
            (prop!("gravity"), Value::Str("bottom|end".to_owned())),
            (Prop::MARGIN, Value::Rect([0.0, 0.0, 20.0, 40.0])),
            (prop!("width"), Value::F64(64.0)),
            (Prop::HEIGHT, Value::F64(64.0)),
            (Prop::RADIUS, Value::F64(32.0)),
            (prop!("align"), Value::Str("center".to_owned())),
            (prop!("justify"), Value::Str("center".to_owned())),
            (prop!("shadow"), Value::Obj(vec![
               (Prop::COLOR.key(), Value::I64(0xFF00_0000)),
               (prop!("opacity").key(), Value::F64(0.24)),
               (Prop::RADIUS.key(), Value::F64(16.0)),
               (prop!("offsetX").key(), Value::F64(0.0)),
               (prop!("offsetY").key(), Value::F64(6.0)),
               (prop!("elevation").key(), Value::F64(8.0)),
               (prop!("elevationColor").key(), Value::I64(0xFF00_0000)),
            ])),
         ],
         vec![icon(ICON_PLUS, 28.0, WHITE)],
      ),
      BLURPLE,
   );
   // Discord's floating action button: round, lifted, and darkening while
   // held with the press program its own buttons run.
   press_program(&mut fab, Variant::Primary);
   fab = pressable(fab, "Browse Plugins", Press::OpenInstall);
   fab
}

/// The gear at the Plugins page header's end, opening Advanced.
pub fn header_gear() -> Tree {
   pressable(
      node(
         ViewKind::View,
         vec![
            (prop!("width"), Value::F64(44.0)),
            (Prop::HEIGHT, Value::F64(44.0)),
            (Prop::MARGIN, Value::Rect([0.0, 0.0, 8.0, 0.0])),
            (prop!("align"), Value::Str("center".to_owned())),
            (prop!("justify"), Value::Str("center".to_owned())),
         ],
         vec![icon(ICON_SETTINGS, 26.0, Color::Text.argb())],
      ),
      "Advanced",
      Press::OpenAdvanced,
   )
}

// ---------------------------------------------------------------------------
// Themes, like Valenced's: Colors, Fonts, Icons and Emojis.

const ICON_DISCORD: &str = "res://discord_logo";
const ICON_PALETTE: &str = "res://ic_mana_paint_palette";
const ICON_CHEVRON: &str = "res://ic_mana_chevron_small_right";
const ICON_DENY: &str = "res://ic_mana_deny";
const ICON_HAND_DENY: &str = "res://ic_mana_hand_request_deny";

fn dot(color: u32) -> Tree {
   node(
      ViewKind::View,
      vec![
         (prop!("width"), Value::F64(18.0)),
         (Prop::HEIGHT, Value::F64(18.0)),
         (Prop::RADIUS, Value::F64(9.0)),
         (prop!("background"), Value::I64(i64::from(color))),
         (prop!("borderColor"), Value::I64(template_color(TRACK))),
         (prop!("borderWidth"), Value::F64(1.0)),
      ],
      Vec::new(),
   )
}

fn dots(colors: [u32; 5]) -> Tree {
   inline(4.0, colors.into_iter().map(dot).collect())
}

/// One of the Themes page's four cards.
fn theme_card(icon_uri: &str, part: &str, name: &str, preview: Option<Tree>, press: Press) -> Tree {
   // Valenced's card: the icon and a chevron, then what it is over its name
   // and a preview, spread over at least 128.
   let kids = vec![
      row(0.0, vec![
         icon(icon_uri, 32.0, Color::Text.argb()),
         grow(spacer(0.0)),
         icon(ICON_CHEVRON, 20.0, Color::Muted.argb()),
      ]),
      column(6.0, vec![
         column(0.0, vec![
            label(part, 14.0, 600, Color::Muted.argb()),
            label(name, 20.0, 700, Color::Text.argb()),
         ]),
         // Every card keeps a preview line, so a row's two cards match.
         preview.unwrap_or_else(|| spacer_block(18.0)),
      ]),
   ];
   let mut card = surface(kids, 16.0, 16.0, 16.0);
   card.set(prop!("width"), None);
   card.set(prop!("flex"), Some(Value::F64(1.0)));
   card.set(prop!("minWidth"), Some(Value::F64(0.0)));
   card.set(prop!("minHeight"), Some(Value::F64(128.0)));
   card.set(prop!("justify"), Some(Value::Str("space-between".to_owned())));
   pressable(card, part, press)
}

/// Two cards side by side at the same height.
fn card_pair(left: Tree, right: Tree) -> Tree {
   let mut pair = row(12.0, vec![left, right]);
   pair.set(prop!("align"), Some(Value::Str("stretch".to_owned())));
   pair
}

pub fn themes_sections() -> Vec<Tree> {
   let colors = crate::theming::colors();
   let pack = crate::theming::icon_pack()
      .and_then(|index| crate::theming::icon_packs().into_iter().nth(index))
      .map(|pack| pack.name)
      .or_else(|| {
         let key = crate::theming::plugin_pack()?;
         crate::theming::plugin_icon_packs()
            .into_iter()
            .find(|(known, _)| *known == key)
            .map(|(_, pack)| pack.name)
      });
   let colors_card = theme_card(
      if colors.id == "discord" { ICON_DISCORD } else { ICON_PALETTE },
      "Colors",
      colors.name,
      Some(dots(colors.dots)),
      Press::OpenThemeColors,
   );
   let font = match crate::theming::font() {
      1 => "System",
      2 => "Imported",
      _ => "Discord",
   };
   let fonts_card = theme_card(
      ICON_DISCORD,
      "Fonts",
      font,
      Some(label("Aa Bb Cc", 15.0, 500, Color::Muted.argb())),
      Press::OpenThemeFonts,
   );
   let icons_card = theme_card(
      if pack.is_some() { ICON_PALETTE } else { ICON_DISCORD },
      "Icons",
      pack.as_deref().unwrap_or("Discord"),
      Some(inline(6.0, vec![
         icon("res://ic_mana_home", 18.0, Color::Text.argb()),
         icon("res://ic_mana_chat", 18.0, Color::Text.argb()),
         icon("res://ic_mana_bell", 18.0, Color::Text.argb()),
         icon("res://ic_mana_user", 18.0, Color::Text.argb()),
         icon(ICON_SETTINGS, 18.0, Color::Text.argb()),
      ])),
      Press::OpenThemeIcons,
   );
   let emoji_pack = crate::theming::emoji_pack().and_then(|key| {
      crate::theming::emoji_choices()
         .into_iter()
         .find(|choice| choice.key == key)
         .map(|choice| choice.name)
   });
   let emojis_card = theme_card(
      if emoji_pack.is_some() { ICON_PALETTE } else { ICON_DISCORD },
      "Emojis",
      emoji_pack.as_deref().unwrap_or("Phone"),
      Some(label(
         "\u{1F600} \u{1F44D} \u{2764}\u{FE0F} \u{1F525}",
         15.0,
         500,
         Color::Text.argb(),
      )),
      Press::OpenThemeEmojis,
   );
   let disabled = crate::theming::disabled();
   let mut sections = vec![
      column(12.0, vec![
         card_pair(colors_card, fonts_card),
         card_pair(icons_card, emojis_card),
      ]),
      text_fill(
         "Theme plugins provide colors, fonts, icons and emojis. Fonts and emojis apply after \
          a reload.",
         14.0,
         500,
         Color::Muted.argb(),
      ),
      // Valenced's two large secondary buttons.
      column(8.0, vec![
         large(button(
            "Manage theme plugins",
            Some(ICON_PLUGIN),
            Variant::Secondary,
            true,
            Press::OpenThemePlugins,
         )),
         large(button("Reset", Some(ICON_DENY), Variant::Secondary, true, Press::ResetThemes)),
      ]),
   ];
   sections.push(section("", vec![if disabled {
      table_row(
         Some(ICON_PALETTE),
         "Enable theming",
         Some("Turn your theme and icon pack back on."),
         None,
         Some(Press::ToggleTheming),
      )
   } else {
      danger_row(
         ICON_HAND_DENY,
         "Disable all theming features",
         Some("You can turn theming back on here later."),
         Press::ToggleTheming,
      )
   }]));
   sections
}

/// Valenced's Manage theme plugins: the plugins that add themes, each
/// turned on and off here, and + to browse for more.
pub fn theme_plugins_sections(plugins: &[PluginInfo]) -> Vec<Tree> {
   let cards = plugins
      .iter()
      .enumerate()
      .filter(|(_, plugin)| phoenix_runtime::plugin_themes::is_theme_plugin(&plugin.name))
      .map(|(index, plugin)| installed_card(index, plugin))
      .collect::<Vec<_>>();
   let list = if cards.is_empty() {
      vec![centered_text(
         "No theme plugins installed. A theme plugin adds color themes, icon packs and emoji packs to Themes. Tap + to browse plugins.",
         16.0,
         500,
         Color::Muted.argb(),
      )]
   } else {
      cards
   };
   vec![card_list("", list), spacer_block(72.0)]
}

pub fn theme_colors_sections() -> Vec<Tree> {
   let current = crate::theming::colors().id;
   let cards = crate::theming::all_colors()
      .into_iter()
      .enumerate()
      .map(|(index, theme)| {
         let card = surface(
            vec![row(12.0, vec![
               grow(column(6.0, vec![
                  label(theme.name, 18.0, 600, Color::Text.argb()),
                  text_fill(theme.description, 15.0, 400, Color::Muted.argb()),
                  dots(theme.dots),
               ])),
               radio(theme.id == current),
            ])],
            16.0,
            8.0,
            16.0,
         );
         pressable(card, theme.name, Press::PickColors(index))
      })
      .collect();
   vec![card_list("", cards)]
}

pub fn theme_icons_sections(draft: &str) -> Vec<Tree> {
   let current = crate::theming::icon_pack();
   let plugin_pack = crate::theming::plugin_pack();
   let mut rows = vec![table_row(
      Some(ICON_DISCORD),
      "Discord",
      Some("Discord's own icons."),
      Some(radio(current.is_none() && plugin_pack.is_none())),
      Some(Press::PickIconPack(None)),
   )];
   for (index, (key, pack)) in crate::theming::plugin_icon_packs().into_iter().enumerate() {
      let Ok(index) = u16::try_from(index) else {
         break;
      };
      rows.push(table_row(
         Some(ICON_PLUGIN),
         &pack.name,
         Some(&*format!("{} icons, from a theme plugin", pack.icons.len())),
         Some(radio(plugin_pack.as_deref() == Some(key.as_str()))),
         Some(Press::PickPluginIcons(index)),
      ));
   }
   for (index, pack) in crate::theming::icon_packs().iter().enumerate() {
      let trailing = inline(10.0, vec![
         icon_button(
            ICON_TRASH,
            "Remove icon pack",
            Variant::Secondary,
            36.0,
            false,
            Press::RemoveIconPack(index),
         ),
         radio(current == Some(index)),
      ]);
      let mut pack_row = table_row(
         Some(ICON_PALETTE),
         &pack.name,
         Some(&*format!("{} icons", pack.icons.len())),
         None,
         Some(Press::PickIconPack(Some(index))),
      );
      if let Some(inner) = pack_row.kids.first_mut() {
         inner.kids.push(trailing);
      }
      rows.push(pack_row);
   }
   let mut add = button("Add icon pack", None, Variant::Primary, true, Press::AddIconPack);
   if draft.trim().is_empty() {
      add.set(prop!("opacity"), Some(Value::F64(0.5)));
   }
   vec![
      column(12.0, vec![
         header("Icon pack URL"),
         text_field(
            Field::IconPack,
            None,
            "https://example.com/icons.json",
            draft,
            InputKind::Text,
         ),
         add,
      ]),
      section("Icon packs", rows),
      text_fill(
         "An icon pack is a JSON file with a \"name\" and \"icons\", which maps Discord's icon \
          names (like ic_mana_home) to https PNG images.",
         14.0,
         400,
         Color::Muted.argb(),
      ),
   ]
}

/// Valenced's emoji packs: the phone's emoji, the built-in packs and theme
/// plugins' packs, each a picture per emoji drawn in place of the text.
pub fn theme_emojis_sections() -> Vec<Tree> {
   let current = crate::theming::emoji_pack();
   let mut rows = vec![table_row(
      Some(ICON_DISCORD),
      "Phone",
      Some("Your phone's own emoji."),
      Some(radio(current.is_none())),
      Some(Press::PickEmojiPack(None)),
   )];
   let mut plugin_rows = Vec::new();
   for (index, choice) in crate::theming::emoji_choices().into_iter().enumerate() {
      let Ok(index) = u16::try_from(index) else {
         break;
      };
      let picked_row = table_row(
         Some(if choice.plugin { ICON_PLUGIN } else { ICON_PALETTE }),
         &choice.name,
         choice.plugin.then_some("From a theme plugin"),
         Some(radio(current.as_deref() == Some(choice.key.as_str()))),
         Some(Press::PickEmojiPack(Some(index))),
      );
      if choice.plugin {
         plugin_rows.push(picked_row);
      } else {
         rows.push(picked_row);
      }
   }
   let mut sections = vec![section("Emoji packs", rows)];
   if !plugin_rows.is_empty() {
      sections.push(section("From theme plugins", plugin_rows));
   }
   sections.push(text_fill(
      "A pack draws its own picture for each emoji in messages, reactions and names. Pictures \
       load from the internet the first time they show.",
      14.0,
      400,
      Color::Muted.argb(),
   ));
   sections
}

pub fn theme_fonts_sections() -> Vec<Tree> {
   vec![
      section("Fonts", vec![
         table_row(
            Some(ICON_DISCORD),
            "Discord",
            Some("gg sans"),
            Some(radio(crate::theming::font() == 0)),
            Some(Press::PickFont(0)),
         ),
         table_row(
            Some(ICON_PALETTE),
            "System",
            Some("Your phone's font"),
            Some(radio(crate::theming::font() == 1)),
            Some(Press::PickFont(1)),
         ),
         table_row(
            Some(ICON_FILE),
            "Imported",
            Some("The last font file you imported"),
            Some(radio(crate::theming::font() == 2)),
            Some(Press::PickFont(2)),
         ),
      ]),
      section("", vec![table_row(
         Some(ICON_FILE),
         "Import a font file",
         Some("A .ttf or .otf file. Fonts apply after Discord restarts."),
         None,
         Some(Press::ImportFont),
      )]),
   ]
}
