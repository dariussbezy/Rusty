//! Wasm plugins' pages: their node trees as views on a plugin full-screen
//! page, swapped in place when the tree changes.

use std::{
   collections::HashMap,
   sync::{
      LazyLock,
      Mutex,
      MutexGuard,
      PoisonError,
      atomic::{
         AtomicU32,
         Ordering,
      },
   },
};

use phoenix_runtime::{
   Align,
   ButtonSize,
   ButtonStyle,
   ButtonVariant,
   IconSpec,
   PageEvent,
   PageKind,
   PageNode,
   PageSpec,
   TextStyle,
   Trailing,
};
use phoenix_ui_mobile::{
   Prop,
   ViewKind,
   prop,
   templates,
};
use phoenix_wire::Value;

use crate::patches::{
   ContributionId,
   Draft,
   Handler,
   Outcome,
   Place,
   wasm::uri,
   worker::{
      Job,
      queue,
   },
};

const TEXT: i64 = 0xFFF6_F6F7;
const MUTED: i64 = 0xFF94_9BA4;
const ACCENT: i64 = 0xFF58_65F2;
const DANGER: i64 = 0xFFDA_373C;
const FILL: i64 = 0xFF4E_5058;
const LINE: i64 = 0x33F6_F6F7;

/// Phone page ids for wasm pages, clear of the ones JS pages count up from.
const FIRST_PAGE: u32 = 1 << 31;

/// The page behind a phone page id: a wasm host page, or a JS plugin's
/// `openPage({ root })`.
struct Shown {
   id:  u64,
   /// The profile tab and profile a tab's page is drawn on.
   tab: Option<(ContributionId, Place)>,
   js:  bool,
}

static PAGES: LazyLock<Mutex<HashMap<u32, Shown>>> = LazyLock::new(Mutex::default);

fn pages() -> MutexGuard<'static, HashMap<u32, Shown>> {
   PAGES.lock().unwrap_or_else(PoisonError::into_inner)
}

fn phone_page(id: u64) -> Option<(u32, Option<(ContributionId, Place)>)> {
   pages()
      .iter()
      .find(|(_, shown)| !shown.js && shown.id == id)
      .map(|(page, shown)| (*page, shown.tab.clone()))
}

fn next_page() -> u32 {
   static NEXT: AtomicU32 = AtomicU32::new(FIRST_PAGE);

   NEXT.fetch_add(1, Ordering::Relaxed)
}

pub fn open(id: u64, page: &PageSpec) {
   let phone = next_page();
   pages().insert(phone, Shown {
      id,
      tab: None,
      js: false,
   });
   queue(Job::OpenTree {
      id:    phone,
      title: page.title.clone(),
      root:  draft(phone, &page.root),
   });
}

/// Draws wasm page `id` as profile tab `tab`'s page on `user`'s profile.
pub fn show_tab(tab: ContributionId, user: u64, id: u64, page: &PageSpec) {
   let phone = next_page();
   let place = Place::User(Some(user.to_string()));
   pages().insert(phone, Shown {
      id,
      tab: Some((tab, place.clone())),
      js: false,
   });
   queue(Job::Evaluated(tab, place, Outcome::Tree {
      page: phone,
      root: page.root.clone(),
   }));
}

pub fn update(id: u64, page: &PageSpec) {
   match phone_page(id) {
      Some((phone, Some((tab, place)))) => {
         queue(Job::Evaluated(tab, place, Outcome::Tree {
            page: phone,
            root: page.root.clone(),
         }));
      },
      Some((phone, None)) => {
         queue(Job::ReplaceTree {
            id:   phone,
            root: draft(phone, &page.root),
         });
      },
      None => {},
   }
}

pub fn close(id: u64) {
   let Some((phone, tab)) = phone_page(id) else {
      return;
   };
   let mut pages = pages();
   pages.remove(&phone);
   match tab {
      Some(shown) if pages.values().any(|other| other.tab.as_ref() == Some(&shown)) => {},
      Some((tab, place)) => queue(Job::Evaluated(tab, place, Outcome::Page(Vec::new()))),
      None => queue(Job::ClosePage(phone)),
   }
}

/// Whether phone page `page` belongs to a wasm plugin, telling it the user
/// closed the page when it does.
pub fn closed(page: u32) -> bool {
   if page < FIRST_PAGE {
      return false;
   }
   let shown = pages().remove(&page);
   match shown {
      Some(shown) if shown.js => js_event(shown.id, PageEvent::Dismissed),
      Some(shown) => phoenix_runtime::wasm_page_event(shown.id, PageEvent::Dismissed),
      None => {},
   }
   true
}

/// Sends a press, a toggle or typing on phone page `page` to its plugin.
pub fn event(page: u32, event: PageEvent) {
   let shown = pages().get(&page).map(|shown| (shown.id, shown.js));
   match shown {
      Some((id, true)) => js_event(id, event),
      Some((id, false)) => phoenix_runtime::wasm_page_event(id, event),
      None => {},
   }
}

fn js_event(id: u64, event: PageEvent) {
   if let (Ok(page), Some(engine)) = (u32::try_from(id), phoenix_runtime::engine()) {
      crate::js::page::tree_event(&engine, page, event);
   }
}

/// The phone page showing JS page `page`.
fn js_phone(page: u32) -> Option<u32> {
   pages()
      .iter()
      .find(|(_, shown)| shown.js && shown.id == u64::from(page))
      .map(|(phone, _)| *phone)
}

/// Opens JS plugin page `page` (`phoenix.ui.openPage({ root })`) drawing
/// `root`.
pub fn open_js(page: u32, title: String, root: &PageNode) {
   let phone = next_page();
   pages().insert(phone, Shown {
      id:  u64::from(page),
      tab: None,
      js:  true,
   });
   queue(Job::OpenTree {
      id: phone,
      title,
      root: draft(phone, root),
   });
}

/// Draws `root` in place of JS page `page`'s tree.
pub fn update_js(page: u32, root: &PageNode) {
   if let Some(phone) = js_phone(page) {
      queue(Job::ReplaceTree {
         id:   phone,
         root: draft(phone, root),
      });
   }
}

/// Closes JS page `page`.
pub fn close_js(page: u32) {
   if let Some(phone) = js_phone(page) {
      pages().remove(&phone);
      queue(Job::ClosePage(phone));
   }
}

fn str(text: &str) -> Value {
   Value::Str(text.to_owned())
}

const fn view(kind: ViewKind, props: Vec<(Prop, Value)>, kids: Vec<Draft>) -> Draft {
   Draft {
      kind,
      props,
      kids,
      press: None,
      src: None,
   }
}

const fn align(align: Align) -> &'static str {
   match align {
      Align::Start => "start",
      Align::Center => "center",
      Align::End => "end",
      Align::Stretch => "stretch",
   }
}

fn label(text: &str, size: f64, weight: i32, color: i64) -> Draft {
   view(
      ViewKind::Text,
      vec![
         (Prop::TEXT, str(text)),
         (Prop::COLOR, Value::I64(color)),
         (Prop::FONT_SIZE, Value::F64(size)),
         (prop!("fontWeight"), Value::I32(weight)),
         (Prop::LINE_HEIGHT, Value::F64(size + 6.0)),
         (Prop::SELECTABLE, Value::Bool(true)),
      ],
      Vec::new(),
   )
}

/// A label inside something pressable, which a selectable text would take
/// the press from.
fn caption(text: &str, size: f64, weight: i32, color: i64) -> Draft {
   let mut caption = label(text, size, weight, color);
   caption.set(Prop::SELECTABLE, None);
   caption
}

fn pressable(mut draft: Draft, label: &str, press: Handler) -> Draft {
   draft.set(Prop::ROLE, Some(str("button")));
   draft.set(Prop::ACCESSIBILITY_LABEL, Some(str(label)));
   draft.set(Prop::ON, Some(Value::Arr(vec![str("press")])));
   draft.press = Some(press);
   draft
}

/// `node` as views on phone page `page`.
pub fn draft(page: u32, node: &PageNode) -> Draft {
   let kids = || node.children.iter().map(|child| draft(page, child)).collect();
   match &node.kind {
      PageKind::Row { gap, align: at, wrap } => {
         let kind = if *wrap {
            ViewKind::Flow
         } else {
            ViewKind::View
         };
         view(
            kind,
            vec![
               (prop!("direction"), str("row")),
               (prop!("gap"), Value::F64(f64::from(gap.px()))),
               (prop!("align"), str(align(*at))),
            ],
            kids(),
         )
      },
      PageKind::Column { gap, align: at } => {
         view(
            ViewKind::View,
            vec![
               (prop!("direction"), str("column")),
               (prop!("width"), str("fill")),
               (prop!("gap"), Value::F64(f64::from(gap.px()))),
               (prop!("align"), str(align(*at))),
            ],
            kids(),
         )
      },
      PageKind::Scroll {
         max_height,
         columns,
      } => scroll(page, node, *max_height, *columns),
      PageKind::Text { text, style, color } => styled(text, *style, *color),
      PageKind::Button {
         label: text,
         icon,
         style,
         active,
         disabled,
      } => button(page, node.key, text, icon.as_ref(), *style, *active, *disabled),
      PageKind::Input {
         text,
         placeholder,
         multiline,
         ..
      } => input(page, node.key, text, placeholder, *multiline),
      PageKind::Image { url, width, height } => {
         view(
            ViewKind::Image,
            vec![
               (prop!("uri"), str(url)),
               (prop!("width"), Value::F64(f64::from(*width))),
               (prop!("height"), Value::F64(f64::from(*height))),
            ],
            Vec::new(),
         )
      },
      PageKind::Icon(icon) => {
         let Some(uri) = uri(Some(icon)) else {
            return view(ViewKind::View, Vec::new(), Vec::new());
         };
         let mut image = view(
            ViewKind::Image,
            vec![
               (prop!("uri"), str(&uri)),
               (prop!("width"), Value::F64(20.0)),
               (prop!("height"), Value::F64(20.0)),
            ],
            Vec::new(),
         );
         if !matches!(icon, IconSpec::Url(_)) {
            image.set(Prop::TINT, Some(Value::I64(MUTED)));
         }
         image
      },
      PageKind::Toggle { label: text, on } => toggle(page, node.key, text, *on),
      PageKind::Group { title, description } => {
         group(page, node, title.as_deref(), description.as_deref())
      },
      PageKind::TableRow {
         label: text,
         sub_label,
         icon,
         trailing,
         danger,
         disabled,
      } => {
         table_row(page, node.key, &RowSpec {
            label:     text,
            sub_label: sub_label.as_deref(),
            icon:      icon.as_ref(),
            trailing,
            danger:    *danger,
            disabled:  *disabled,
         })
      },
      PageKind::DesignButton {
         text,
         icon,
         variant,
         size,
         disabled,
         grow,
      } => {
         design_button(page, node.key, &ButtonSpec {
            text,
            icon: icon.as_ref(),
            variant: *variant,
            size: *size,
            disabled: *disabled,
            grow: *grow,
         })
      },
      PageKind::Divider => {
         view(
            ViewKind::View,
            vec![
               (prop!("width"), str("fill")),
               (prop!("height"), Value::F64(1.0)),
               (prop!("background"), Value::I64(LINE)),
            ],
            Vec::new(),
         )
      },
   }
}

fn styled(text: &str, style: TextStyle, color: Option<u32>) -> Draft {
   let color = color.map(|rgb| 0xFF00_0000 | i64::from(rgb));
   match style {
      TextStyle::Heading => label(text, 18.0, 700, color.unwrap_or(TEXT)),
      TextStyle::Label => label(text, 12.0, 600, color.unwrap_or(MUTED)),
      TextStyle::Muted => label(text, 14.0, 400, color.unwrap_or(MUTED)),
      TextStyle::Body => label(text, 14.0, 400, color.unwrap_or(TEXT)),
      TextStyle::Code { highlight } => {
         let mut code = label(text, 12.0, 400, color.unwrap_or(TEXT));
         code.set(Prop::FONT_FAMILY, Some(str("monospace")));
         if highlight {
            super::pages::highlight_code(&mut code, text);
         }
         view(
            ViewKind::View,
            vec![
               (prop!("width"), str("fill")),
               (prop!("background"), Value::I64(0xFF14_1518)),
               (Prop::PADDING, Value::Rect([12.0, 10.0, 12.0, 10.0])),
               (prop!("radius"), Value::F64(8.0)),
            ],
            vec![code],
         )
      },
   }
}

fn scroll(page: u32, node: &PageNode, max_height: Option<u32>, columns: u8) -> Draft {
   let rows = if columns <= 1 {
      node.children.iter().map(|child| draft(page, child)).collect()
   } else {
      node
         .children
         .chunks(usize::from(columns))
         .map(|chunk| {
            view(
               ViewKind::View,
               vec![
                  (prop!("direction"), str("row")),
                  (prop!("gap"), Value::F64(8.0)),
               ],
               chunk.iter().map(|child| draft(page, child)).collect(),
            )
         })
         .collect()
   };
   let content = view(
      ViewKind::View,
      vec![
         (prop!("direction"), str("column")),
         (prop!("width"), str("fill")),
         (prop!("gap"), Value::F64(8.0)),
      ],
      rows,
   );
   let mut props = vec![(prop!("width"), str("fill"))];
   if let Some(height) = max_height {
      props.push((prop!("maxHeight"), Value::F64(f64::from(height))));
   }
   view(ViewKind::Scroll, props, vec![content])
}

fn button(
   page: u32,
   key: u32,
   text: &str,
   icon: Option<&IconSpec>,
   style: ButtonStyle,
   active: bool,
   disabled: bool,
) -> Draft {
   let (fill, color) = match style {
      ButtonStyle::Primary => (ACCENT, TEXT),
      ButtonStyle::Danger => (DANGER, TEXT),
      ButtonStyle::Ghost | ButtonStyle::Icon => (0, if active { ACCENT } else { TEXT }),
      ButtonStyle::Secondary | ButtonStyle::Pill => (if active { ACCENT } else { FILL }, TEXT),
   };
   let mut kids = Vec::new();
   if let Some(uri) = uri(icon) {
      let mut image = view(
         ViewKind::Image,
         vec![
            (prop!("uri"), str(&uri)),
            (prop!("width"), Value::F64(18.0)),
            (prop!("height"), Value::F64(18.0)),
         ],
         Vec::new(),
      );
      image.set(Prop::TINT, Some(Value::I64(color)));
      kids.push(image);
   }
   if style != ButtonStyle::Icon || kids.is_empty() {
      kids.push(caption(text, 14.0, 600, color));
   }
   let radius = if style == ButtonStyle::Pill { 18.0 } else { 8.0 };
   let mut props = vec![
      (prop!("direction"), str("row")),
      (prop!("align"), str("center")),
      (prop!("justify"), str("center")),
      (prop!("gap"), Value::F64(6.0)),
      (Prop::PADDING, Value::Rect([14.0, 8.0, 14.0, 8.0])),
      (prop!("radius"), Value::F64(radius)),
   ];
   if fill != 0 {
      props.push((prop!("background"), Value::I64(fill)));
   }
   if disabled {
      props.push((prop!("opacity"), Value::F64(0.5)));
   }
   let button = view(ViewKind::View, props, kids);
   if disabled {
      return button;
   }
   pressable(button, text, Handler::Tree {
      page,
      key,
      toggle: None,
   })
}

fn toggle(page: u32, key: u32, text: &str, on: bool) -> Draft {
   let knob = view(
      ViewKind::View,
      vec![
         (prop!("width"), Value::F64(20.0)),
         (prop!("height"), Value::F64(20.0)),
         (prop!("radius"), Value::F64(10.0)),
         (prop!("background"), Value::I64(TEXT)),
      ],
      Vec::new(),
   );
   let track = view(
      ViewKind::View,
      vec![
         (prop!("direction"), str("row")),
         (prop!("justify"), str(if on { "end" } else { "start" })),
         (Prop::PADDING, Value::Rect([2.0, 2.0, 2.0, 2.0])),
         (prop!("width"), Value::F64(44.0)),
         (prop!("radius"), Value::F64(12.0)),
         (prop!("background"), Value::I64(if on { ACCENT } else { FILL })),
      ],
      vec![knob],
   );
   let mut name = caption(text, 15.0, 500, TEXT);
   name.set(prop!("flex"), Some(Value::F64(1.0)));
   let row = view(
      ViewKind::View,
      vec![
         (prop!("direction"), str("row")),
         (prop!("width"), str("fill")),
         (prop!("align"), str("center")),
         (prop!("gap"), Value::F64(12.0)),
         (Prop::PADDING, Value::Rect([0.0, 6.0, 0.0, 6.0])),
      ],
      vec![name, track],
   );
   let mut row = pressable(row, text, Handler::Tree {
      page,
      key,
      toggle: Some(!on),
   });
   row.set(prop!("accessibilityChecked"), Some(Value::Bool(on)));
   row
}

/// Phoenix's search box without its icon, `root > frame > row > input`.
fn input(page: u32, key: u32, text: &str, placeholder: &str, multiline: bool) -> Draft {
   let mut root = Draft::from_node(&templates().input);
   let Some(row) = root
      .kids
      .first_mut()
      .and_then(|frame| frame.kids.first_mut())
   else {
      return root;
   };
   if row.kids.len() > 1 {
      row.kids.remove(0);
   }
   if let Some(input) = row.kids.first_mut() {
      input.set(Prop::MARGIN, None);
      input.set(Prop::PLACEHOLDER, Some(str(placeholder)));
      input.set(Prop::VALUE, Some(str(text)));
      input.set(Prop::COLOR, Some(Value::I64(TEXT)));
      input.set(prop!("placeholderColor"), Some(Value::I64(MUTED)));
      input.set(Prop::ROLE, None);
      input.set(Prop::ACCESSIBILITY_ID, None);
      input.set(prop!("multiline"), multiline.then_some(Value::Bool(true)));
      input.set(Prop::ON, Some(Value::Arr(vec![str("changeText")])));
      input.press = Some(Handler::TreeInput { page, key });
   }
   root
}

// ---------------------------------------------------------------------------
// `design`: Discord's table groups, rows and buttons, from the captured
// settings layouts.

const RADII: [Prop; 5] = [
   Prop::RADIUS,
   Prop::RADIUS_TOP_LEFT,
   Prop::RADIUS_TOP_RIGHT,
   Prop::RADIUS_BOTTOM_LEFT,
   Prop::RADIUS_BOTTOM_RIGHT,
];
const ICON_CHECK: &str = "res://ic_mana_checkmark_large";

/// A row the group rounds, so it keeps no corners of its own.
fn square(draft: &mut Draft) {
   draft.props.retain(|(key, _)| !RADII.contains(key));
}

/// Discord's settings group: `title` over the children as rows with dividers
/// between, and `description` under them.
fn group(page: u32, node: &PageNode, title: Option<&str>, description: Option<&str>) -> Draft {
   let layouts = templates();
   let mut section = Draft::from_node(&layouts.section);
   if let Some(title) = title.filter(|title| !title.is_empty()) {
      let mut header = Draft::from_node(&layouts.header);
      header.set(Prop::TEXT, Some(str(title)));
      section.kids.push(header);
   }
   if !node.children.is_empty() {
      let mut group = Draft::from_node(&layouts.group);
      group.kids = node
         .children
         .iter()
         .enumerate()
         .flat_map(|(index, child)| {
            let divider = (index > 0).then(|| Draft::from_node(&layouts.divider));
            divider.into_iter().chain([draft(page, child)])
         })
         .collect();
      section.kids.push(group);
   }
   if let Some(description) = description.filter(|text| !text.is_empty()) {
      let mut note = label(description, 12.0, 500, MUTED);
      note.set(Prop::PADDING, Some(Value::Rect([16.0, 8.0, 16.0, 0.0])));
      section.kids.push(note);
   }
   section
}

struct RowSpec<'a> {
   label:     &'a str,
   sub_label: Option<&'a str>,
   icon:      Option<&'a IconSpec>,
   trailing:  &'a Trailing,
   danger:    bool,
   disabled:  bool,
}

/// One of Discord's table rows. A row with a second line or a switch starts
/// from the switch row's layout, `root > row > [icon, column > [title,
/// subtitle], switch]`; any other from the button row's, `root > row > [icon,
/// label, chevron]`.
fn table_row(page: u32, key: u32, row: &RowSpec<'_>) -> Draft {
   let layouts = templates();
   let switch = match row.trailing {
      Trailing::Switch(on) => Some(*on),
      _ => None,
   };
   let two_lines = row.sub_label.is_some() || switch.is_some();
   let mut root = Draft::from_node(if two_lines {
      &layouts.switch_row
   } else {
      &layouts.button_row
   });
   square(&mut root);
   root.set(Prop::ACCESSIBILITY_ID, None);
   root.set(Prop::ACCESSIBILITY_LABEL, Some(str(row.label)));
   let color = row.danger.then_some(DANGER);
   // The chevron's holder from the button row, for a two-line row's end.
   let chevron = || {
      layouts
         .button_row
         .kids
         .first()
         .and_then(|inner| inner.kids.get(2))
         .map(Draft::from_node)
   };
   let mut checked = match row.trailing {
      Trailing::Checkbox(on) | Trailing::Radio(on) => Some(*on),
      _ => None,
   };
   let toggle = match row.trailing {
      Trailing::Switch(on) | Trailing::Checkbox(on) => Some(!on),
      Trailing::Radio(_) => Some(true),
      Trailing::None | Trailing::Arrow | Trailing::Value(_) => None,
   };
   if let Some(inner) = root.kids.first_mut() {
      if two_lines {
         if let Some(column) = inner.kids.get_mut(1) {
            if let Some(title) = column.kids.get_mut(0) {
               title.set(Prop::TEXT, Some(str(row.label)));
               if let Some(color) = color {
                  title.set(Prop::COLOR, Some(Value::I64(color)));
               }
            }
            match row.sub_label {
               Some(sub_label) => {
                  if let Some(subtitle) = column.kids.get_mut(1) {
                     subtitle.set(Prop::TEXT, Some(str(sub_label)));
                  }
               },
               None => column.kids.truncate(1),
            }
         }
         match switch {
            Some(on) => {
               if let Some(track) = inner.kids.get_mut(2).and_then(|wrap| wrap.kids.get_mut(0)) {
                  // The template is the switch turned on.
                  if !on {
                     track.props = layouts.track_off.clone();
                     if let Some(knob) = track.kids.get_mut(0) {
                        knob.props = layouts.knob_off.clone();
                     }
                  }
                  if !row.disabled {
                     track.press = Some(Handler::Tree { page, key, toggle });
                  }
               }
               checked = Some(on);
            },
            None => {
               inner.kids.truncate(2);
               inner.kids.extend(trailing_end(row.trailing, chevron));
            },
         }
      } else {
         if let Some(title) = inner.kids.get_mut(1) {
            title.set(Prop::TEXT, Some(str(row.label)));
            if let Some(color) = color {
               title.set(Prop::COLOR, Some(Value::I64(color)));
            }
         }
         inner.kids.truncate(2);
         inner.kids.extend(trailing_end(row.trailing, chevron));
      }
      match uri(row.icon) {
         Some(uri) => {
            if let Some(icon) = inner.kids.get_mut(0) {
               icon.set(Prop::URI, Some(str(&uri)));
               if let Some(color) = color {
                  icon.set(Prop::TINT, Some(Value::I64(color)));
               }
            }
         },
         None if !inner.kids.is_empty() => {
            inner.kids.remove(0);
         },
         None => {},
      }
   }
   if let Some(on) = checked {
      root.set(Prop::ACCESSIBILITY_CHECKED, Some(Value::Bool(on)));
   }
   if row.disabled {
      root.set(Prop::ON, None);
      root.set(Prop::ROLE, None);
      root.set(prop!("opacity"), Some(Value::F64(0.5)));
      return root;
   }
   root.set(Prop::ROLE, Some(str("button")));
   root.set(Prop::ON, Some(Value::Arr(vec![str("press")])));
   root.press = Some(Handler::Tree { page, key, toggle });
   root
}

/// What goes at the end of a row without a switch: the chevron, a check for
/// a checked box or radio, or a value's text.
fn trailing_end(trailing: &Trailing, chevron: impl Fn() -> Option<Draft>) -> Option<Draft> {
   match trailing {
      Trailing::Arrow => chevron(),
      Trailing::Checkbox(true) | Trailing::Radio(true) => {
         let mut holder = chevron()?;
         if let Some(image) = holder.kids.first_mut() {
            image.set(Prop::URI, Some(str(ICON_CHECK)));
            image.set(Prop::TINT, Some(Value::I64(ACCENT)));
         }
         Some(holder)
      },
      Trailing::Value(text) => Some(caption(text, 14.0, 500, MUTED)),
      Trailing::None | Trailing::Switch(_) | Trailing::Checkbox(false) | Trailing::Radio(false) => {
         None
      },
   }
}

struct ButtonSpec<'a> {
   text:     &'a str,
   icon:     Option<&'a IconSpec>,
   variant:  ButtonVariant,
   size:     ButtonSize,
   disabled: bool,
   grow:     bool,
}

/// Discord's button as the captured one is laid out: 8 of radius, a
/// hairline border and 14 semibold text, at its size's height and padding.
fn design_button(page: u32, key: u32, spec: &ButtonSpec<'_>) -> Draft {
   let (fill, pressed, color, border) = match spec.variant {
      ButtonVariant::Primary => (ACCENT, 0xFF47_52C4, TEXT, 0x14FF_FFFF),
      ButtonVariant::Secondary => (0x1F97_979F, 0x3397_979F, TEXT, 0x0A97_979F),
      ButtonVariant::Tertiary => (0, LINE, TEXT, 0),
      ButtonVariant::Destructive => (DANGER, 0xFFA1_2829, TEXT, 0x14FF_FFFF),
   };
   let (height, font, icon_size, padding) = match spec.size {
      ButtonSize::Small => (32.0, 14.0, 16.0, [12.0, 6.0, 12.0, 6.0]),
      ButtonSize::Medium => (40.0, 14.0, 18.0, [21.0, 10.0, 21.0, 10.0]),
      ButtonSize::Large => (48.0, 16.0, 20.0, [24.0, 12.0, 24.0, 12.0]),
   };
   let mut kids = Vec::new();
   if let Some(uri) = uri(spec.icon) {
      let mut image = view(
         ViewKind::Image,
         vec![
            (prop!("uri"), str(&uri)),
            (prop!("width"), Value::F64(icon_size)),
            (prop!("height"), Value::F64(icon_size)),
         ],
         Vec::new(),
      );
      image.set(Prop::TINT, Some(Value::I64(color)));
      kids.push(image);
   }
   if !spec.text.is_empty() {
      kids.push(caption(spec.text, font, 600, color));
   }
   let mut props = vec![
      (prop!("direction"), str("row")),
      (prop!("align"), str("center")),
      (prop!("justify"), str("center")),
      (prop!("gap"), Value::F64(8.0)),
      (prop!("minHeight"), Value::F64(height)),
      (prop!("radius"), Value::F64(8.0)),
      (Prop::PADDING, Value::Rect(padding)),
      (prop!("activeBackground"), Value::I64(pressed)),
   ];
   if border != 0 {
      props.push((prop!("borderWidth"), Value::F64(1.0)));
      props.push((prop!("borderColor"), Value::I64(border)));
   }
   if spec.grow {
      props.push((prop!("width"), str("fill")));
   }
   if fill != 0 {
      props.push((prop!("background"), Value::I64(fill)));
   }
   if spec.disabled {
      props.push((prop!("opacity"), Value::F64(0.5)));
      return view(ViewKind::View, props, kids);
   }
   pressable(view(ViewKind::View, props, kids), spec.text, Handler::Tree {
      page,
      key,
      toggle: None,
   })
}
