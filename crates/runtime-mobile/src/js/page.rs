//! Profile tab pages drawn from blocks, and full-screen pages from
//! `phoenix.ui.openPage`: sections, or a tree of components drawn like a wasm
//! plugin's page, Discord's table groups, rows and buttons included.

use std::collections::HashMap;

use phoenix_runtime::js::{
   Engine,
   checked_icon,
   image_allowed,
};
use phoenix_runtime::{
   Align,
   ButtonSize,
   ButtonVariant,
   IconSpec,
   PageEvent,
   PageKind,
   PageNode,
   Space,
   TextStyle,
   Trailing,
};
use rquickjs::{
   CatchResultExt,
   Ctx,
   Exception,
   Function,
   Object,
   Value,
};

use crate::{
   js::Mobile,
   patches::{
      self,
      ContributionId,
      Outcome,
      Place,
   },
};

/// Profiles whose page callbacks a tab keeps.
const PAGES_CAP: usize = 64;

/// Runs handler `index` of the page contribution `id` drew at `place`,
/// with the text of the box it belongs to, if any.
pub fn ui_block(
   engine: &Engine,
   id: ContributionId,
   place: &Place,
   index: u32,
   text: Option<String>,
) {
   engine.with(|ctx| {
      let Some((plugin, handler)) = ctx.userdata::<Mobile<'_>>().and_then(|registry| {
         let callbacks = registry.ui.borrow();
         let callbacks = callbacks.get(&id)?;
         let handler = callbacks
            .pages
            .get(place)?
            .get(usize::try_from(index).ok()?)?;
         Some((callbacks.plugin.clone(), handler.clone()))
      }) else {
         return;
      };
      if let Err(err) = handler.call::<_, Value<'_>>((text,)).catch(&ctx) {
         log::error!("[{plugin}] page: {err}");
      }
   });
}

/// Runs button `index` on plugin full-screen page `page`.
pub fn page_press(engine: &Engine, page: u32, index: u32) {
   engine.with(|ctx| {
      let Some((plugin, handler)) = ctx.userdata::<Mobile<'_>>().and_then(|registry| {
         let pages = registry.open_pages.borrow();
         let (plugin, handlers) = pages.get(&page)?;
         let handler = handlers.get(usize::try_from(index).ok()?)?;
         Some((plugin.clone(), handler.clone()))
      }) else {
         return;
      };
      if let Err(err) = handler.call::<_, Value<'_>>(()).catch(&ctx) {
         log::error!("[{plugin}] page button: {err}");
      }
   });
}

/// Drops button callbacks for a closed plugin full-screen page.
pub fn page_closed(engine: &Engine, page: u32) {
   engine.with(|ctx| {
      if let Some(registry) = ctx.userdata::<Mobile<'_>>() {
         registry.open_pages.borrow_mut().remove(&page);
      }
   });
}

/// A profile tab's `render` result as the page it draws. Its callbacks stay
/// here, numbered in the order the blocks name them.
pub fn page_of<'js>(
   ctx: &Ctx<'js>,
   id: ContributionId,
   place: &Place,
   value: Option<&Value<'js>>,
) -> Outcome {
   let mut handlers = Vec::new();
   let plugin = ctx
      .userdata::<Mobile<'js>>()
      .and_then(|registry| Some(registry.ui.borrow().get(&id)?.plugin.clone()))
      .unwrap_or_default();
   let allowed = |uri: &str| image_allowed(ctx, &plugin, uri);
   let blocks = value.and_then(Value::as_array).map_or_else(
      || {
         vec![patches::Block::Text {
            title: None,
            text:  "This tab could not be drawn.".to_owned(),
            color: None,
         }]
      },
      |array| {
         array
            .iter::<Value<'js>>()
            .filter_map(|block| block_of(block.ok()?.as_object()?, &mut handlers, &allowed))
            .collect()
      },
   );
   if let Some(registry) = ctx.userdata::<Mobile<'js>>()
      && let Some(callbacks) = registry.ui.borrow_mut().get_mut(&id)
   {
      if callbacks.pages.len() >= PAGES_CAP {
         callbacks.pages.clear();
      }
      callbacks.pages.insert(place.clone(), handlers);
   }
   Outcome::Page(blocks)
}

/// The `{label, danger?, color?, onPress?}` objects in `object[key]`.
fn actions_of<'js>(
   object: &Object<'js>,
   key: &str,
   handler: &mut impl FnMut(&Object<'js>, &str) -> Option<u32>,
) -> Vec<patches::BlockAction> {
   let Some(array) = object
      .get::<_, Option<rquickjs::Array<'js>>>(key)
      .ok()
      .flatten()
   else {
      return Vec::new();
   };
   array
      .iter::<Object<'js>>()
      .filter_map(|action| {
         let action = action.ok()?;
         Some(patches::BlockAction {
            label:   action.get::<_, Option<String>>("label").ok().flatten()?,
            danger:  action
               .get::<_, Option<bool>>("danger")
               .ok()
               .flatten()
               .unwrap_or_default(),
            color:   action
               .get::<_, Option<f64>>("color")
               .ok()
               .flatten()
               .map(|color| {
                  #[expect(clippy::cast_possible_truncation, reason = "colors are 32-bit ARGB")]
                  let color = color as i64;
                  color
               }),
            handler: handler(&action, "onPress"),
         })
      })
      .collect()
}

fn block_of<'js>(
   object: &Object<'js>,
   handlers: &mut Vec<Function<'js>>,
   allowed: &dyn Fn(&str) -> bool,
) -> Option<patches::Block> {
   let text = |object: &Object<'js>, key: &str| object.get::<_, Option<String>>(key).ok().flatten();
   let flag = |object: &Object<'js>, key: &str| {
      object
         .get::<_, Option<bool>>(key)
         .ok()
         .flatten()
         .unwrap_or_default()
   };
   let mut handler = |object: &Object<'js>, key: &str| {
      let function = object.get::<_, Option<Function<'js>>>(key).ok().flatten()?;
      handlers.push(function);
      u32::try_from(handlers.len() - 1).ok()
   };
   let block = match text(object, "type")?.as_str() {
      "text" => {
         patches::Block::Text {
            title: text(object, "title"),
            text:  text(object, "text")?,
            color: object
               .get::<_, Option<f64>>("color")
               .ok()
               .flatten()
               .map(|color| {
                  #[expect(clippy::cast_possible_truncation, reason = "colors are 32-bit ARGB")]
                  let color = color as i64;
                  color
               }),
         }
      },
      "entry" => {
         let actions = actions_of(object, "actions", &mut handler);
         let strings = |key: &str| {
            object
               .get::<_, Option<Vec<String>>>(key)
               .ok()
               .flatten()
               .unwrap_or_default()
         };
         patches::Block::Entry {
            avatar: text(object, "avatar").filter(|uri| allowed(uri)),
            title: text(object, "title")?,
            subtitle: text(object, "subtitle"),
            text: text(object, "text").unwrap_or_default(),
            badges: strings("badges")
               .into_iter()
               .filter(|uri| allowed(uri))
               .collect(),
            images: strings("images")
               .into_iter()
               .filter(|uri| allowed(uri))
               .collect(),
            actions,
            side: actions_of(object, "side", &mut handler),
            hold: handler(object, "onLongPress"),
         }
      },
      "buttons" => patches::Block::Buttons(actions_of(object, "buttons", &mut handler)),
      "input" => {
         let submit = handler(object, "onSubmit")?;
         patches::Block::Input {
            placeholder: text(object, "placeholder").unwrap_or_default(),
            handler:     submit,
            send:        flag(object, "sendButton"),
         }
      },
      "button" => {
         patches::Block::Button {
            label:   text(object, "label")?,
            danger:  flag(object, "danger"),
            handler: handler(object, "onPress")?,
         }
      },
      _ => return None,
   };
   Some(block)
}

pub fn add_page<'js>(ctx: &Ctx<'js>, plugin: &str, ui: &Object<'js>) -> rquickjs::Result<()> {
   let owner = plugin.to_owned();
   ui.set(
      "openPage",
      Function::new(ctx.clone(), move |ctx: Ctx<'js>, options: Object<'js>| {
         static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
         let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
         let title = options
            .get::<_, Option<String>>("title")?
            .unwrap_or_else(|| owner.clone());
         if let Some(root) = options.get::<_, Option<Object<'js>>>("root")? {
            return open_tree(&ctx, &owner, id, title, &root);
         }
         let raw_sections = options
            .get::<_, Option<Vec<Object<'js>>>>("sections")?
            .unwrap_or_default();
         let mut handlers = Vec::new();
         let mut sections = Vec::new();
         for sec in raw_sections {
            let kind = sec.get::<_, Option<String>>("type")?.unwrap_or_default();
            let heading = sec.get::<_, Option<String>>("title")?;
            match kind.as_str() {
               "code" => {
                  sections.push(patches::pages::PageSection::Code {
                     title:     heading,
                     text:      sec.get::<_, Option<String>>("text")?.unwrap_or_default(),
                     monospace: sec.get::<_, Option<bool>>("monospace")?.unwrap_or(true),
                     highlight: sec.get::<_, Option<bool>>("highlight")?.unwrap_or(false),
                  });
               },
               "text" => {
                  sections.push(patches::pages::PageSection::Text {
                     title: heading,
                     text:  sec.get::<_, Option<String>>("text")?.unwrap_or_default(),
                  });
               },
               "buttons" => {
                  let raw_buttons = sec
                     .get::<_, Option<Vec<Object<'js>>>>("buttons")?
                     .unwrap_or_default();
                  let mut buttons = Vec::new();
                  for btn in raw_buttons {
                     let Some(label) = btn.get::<_, Option<String>>("label")? else {
                        continue;
                     };
                     let Some(on_press) = btn.get::<_, Option<Function<'js>>>("onPress")? else {
                        continue;
                     };
                     #[expect(clippy::cast_possible_truncation, reason = "pages have few buttons")]
                     let index = handlers.len() as u32;
                     handlers.push(on_press);
                     buttons.push(patches::pages::PageButton {
                        label,
                        icon: checked_icon(&ctx, &owner, btn.get::<_, Option<String>>("icon")?)?,
                        danger: btn.get::<_, Option<bool>>("danger")?.unwrap_or(false),
                        index,
                     });
                  }
                  sections.push(patches::pages::PageSection::Buttons {
                     title: heading,
                     buttons,
                  });
               },
               _ => {},
            }
         }
         ctx.userdata::<Mobile<'js>>()
            .ok_or_else(|| Exception::throw_internal(&ctx, "no registry"))?
            .open_pages
            .borrow_mut()
            .insert(id, (owner.clone(), handlers));
         patches::pages::open_page(id, title, sections);
         let handle = Object::new(ctx.clone())?;
         handle.set(
            "close",
            Function::new(ctx, move || patches::pages::close_page(id))?,
         )?;
         Ok::<_, rquickjs::Error>(handle)
      })?,
   )?;
   // phoenix.ui.render, h and the hooks, written in JS over openPage.
   let install = ctx.eval::<Function<'js>, _>(REACT)?;
   install.call::<_, ()>((ui.clone(),))?;
   Ok(())
}

/// The React-like layer over `openPage({ root })`.
const REACT: &str = include_str!("react.js");

/// Each node's callback on one tree page, by key.
type Callbacks<'js> = HashMap<u32, Function<'js>>;

/// `openPage({ root })`: draws `root` and hands back `update` and `close`.
fn open_tree<'js>(
   ctx: &Ctx<'js>,
   plugin: &str,
   id: u32,
   title: String,
   root: &Object<'js>,
) -> rquickjs::Result<Object<'js>> {
   let mut callbacks = Callbacks::new();
   let tree = tree_node(ctx, plugin, root, &mut callbacks, &mut 0)?;
   ctx.userdata::<Mobile<'js>>()
      .ok_or_else(|| Exception::throw_internal(ctx, "no registry"))?
      .open_trees
      .borrow_mut()
      .insert(id, (plugin.to_owned(), callbacks));
   patches::tree::open_js(id, title, &tree);
   let handle = Object::new(ctx.clone())?;
   let owner = plugin.to_owned();
   handle.set(
      "update",
      Function::new(ctx.clone(), move |ctx: Ctx<'js>, root: Object<'js>| {
         let mut callbacks = Callbacks::new();
         let tree = tree_node(&ctx, &owner, &root, &mut callbacks, &mut 0)?;
         let registry = ctx
            .userdata::<Mobile<'js>>()
            .ok_or_else(|| Exception::throw_internal(&ctx, "no registry"))?;
         let mut trees = registry.open_trees.borrow_mut();
         // A page the user closed stays closed.
         let Some((_, kept)) = trees.get_mut(&id) else {
            return Ok(());
         };
         *kept = callbacks;
         drop(trees);
         patches::tree::update_js(id, &tree);
         Ok::<_, rquickjs::Error>(())
      })?,
   )?;
   handle.set(
      "close",
      Function::new(ctx.clone(), move |ctx: Ctx<'js>| {
         if let Some(registry) = ctx.userdata::<Mobile<'js>>() {
            registry.open_trees.borrow_mut().remove(&id);
         }
         patches::tree::close_js(id);
      })?,
   )?;
   Ok(handle)
}

/// Runs the callback of the node `event` names on tree page `page`, or
/// forgets the page when the user closed it.
pub fn tree_event(engine: &Engine, page: u32, event: PageEvent) {
   engine.with(|ctx| {
      let Some(registry) = ctx.userdata::<Mobile<'_>>() else {
         return;
      };
      let key = match &event {
         PageEvent::Pressed(key) | PageEvent::Toggled(key, _) | PageEvent::Typed(key, _) => *key,
         PageEvent::Dismissed => {
            registry.open_trees.borrow_mut().remove(&page);
            return;
         },
      };
      let found = registry
         .open_trees
         .borrow()
         .get(&page)
         .and_then(|(plugin, callbacks)| Some((plugin.clone(), callbacks.get(&key)?.clone())));
      let Some((plugin, callback)) = found else {
         return;
      };
      let result = match event {
         PageEvent::Toggled(_, on) => callback.call::<_, Value<'_>>((on,)),
         PageEvent::Typed(_, text) => callback.call::<_, Value<'_>>((text,)),
         PageEvent::Pressed(_) | PageEvent::Dismissed => callback.call::<_, Value<'_>>(()),
      };
      if let Err(err) = result.catch(&ctx) {
         log::error!("[{plugin}] page: {err}");
      }
   });
}

fn string(object: &Object<'_>, key: &str) -> rquickjs::Result<Option<String>> {
   object.get::<_, Option<String>>(key)
}

fn flag(object: &Object<'_>, key: &str) -> rquickjs::Result<bool> {
   Ok(object.get::<_, Option<bool>>(key)?.unwrap_or(false))
}

fn space(object: &Object<'_>) -> rquickjs::Result<Space> {
   Ok(match string(object, "gap")?.as_deref() {
      Some("none") => Space::None,
      Some("xs") => Space::Xs,
      Some("md") => Space::Md,
      Some("lg") => Space::Lg,
      Some("xl") => Space::Xl,
      _ => Space::Sm,
   })
}

fn alignment(object: &Object<'_>) -> rquickjs::Result<Align> {
   Ok(match string(object, "align")?.as_deref() {
      Some("center") => Align::Center,
      Some("end") => Align::End,
      Some("stretch") => Align::Stretch,
      _ => Align::Start,
   })
}

/// A `res://` drawable or an image link the plugin may load, as an icon.
fn icon<'js>(ctx: &Ctx<'js>, plugin: &str, object: &Object<'js>) -> rquickjs::Result<Option<IconSpec>> {
   Ok(checked_icon(ctx, plugin, string(object, "icon")?)?.map(IconSpec::Url))
}

/// What a row shows at its end: `"arrow"`, or `{ value }`, `{ switch }`,
/// `{ checkbox }` or `{ radio }`.
fn trailing<'js>(object: &Object<'js>) -> rquickjs::Result<Trailing> {
   let Some(value) = object.get::<_, Option<Value<'js>>>("trailing")? else {
      return Ok(Trailing::None);
   };
   if let Some(text) = value.as_string() {
      return Ok(if text.to_string()? == "arrow" {
         Trailing::Arrow
      } else {
         Trailing::None
      });
   }
   let Some(end) = value.as_object() else {
      return Ok(Trailing::None);
   };
   Ok(if let Some(text) = string(end, "value")? {
      Trailing::Value(text)
   } else if let Some(on) = end.get::<_, Option<bool>>("switch")? {
      Trailing::Switch(on)
   } else if let Some(on) = end.get::<_, Option<bool>>("checkbox")? {
      Trailing::Checkbox(on)
   } else if let Some(on) = end.get::<_, Option<bool>>("radio")? {
      Trailing::Radio(on)
   } else {
      Trailing::None
   })
}

/// `object` and everything under it as a page node, numbering nodes in order
/// from `next` and keeping their callbacks in `callbacks`.
fn tree_node<'js>(
   ctx: &Ctx<'js>,
   plugin: &str,
   object: &Object<'js>,
   callbacks: &mut Callbacks<'js>,
   next: &mut u32,
) -> rquickjs::Result<PageNode> {
   let key = *next;
   *next += 1;
   let kind_name = string(object, "type")?.unwrap_or_default();
   // Keeps the node's `name` callback, unless it has one already.
   let keep = |callbacks: &mut Callbacks<'js>, name: &str| -> rquickjs::Result<()> {
      if !callbacks.contains_key(&key)
         && let Some(callback) = object.get::<_, Option<Function<'js>>>(name)?
      {
         callbacks.insert(key, callback);
      }
      Ok(())
   };
   let kind = match kind_name.as_str() {
      "column" => {
         PageKind::Column {
            gap:   space(object)?,
            align: alignment(object)?,
         }
      },
      "row" => {
         PageKind::Row {
            gap:   space(object)?,
            align: alignment(object)?,
            wrap:  flag(object, "wrap")?,
         }
      },
      "scroll" => {
         PageKind::Scroll {
            max_height: object.get::<_, Option<u32>>("maxHeight")?,
            columns:    object.get::<_, Option<u8>>("columns")?.unwrap_or(1),
         }
      },
      "text" => {
         PageKind::Text {
            text:  string(object, "text")?.unwrap_or_default(),
            style: match string(object, "style")?.as_deref() {
               Some("muted") => TextStyle::Muted,
               Some("heading") => TextStyle::Heading,
               Some("label") => TextStyle::Label,
               Some("code") => TextStyle::Code { highlight: flag(object, "highlight")? },
               _ => TextStyle::Body,
            },
            color: object.get::<_, Option<u32>>("color")?,
         }
      },
      "group" => {
         PageKind::Group {
            title:       string(object, "title")?,
            description: string(object, "description")?,
         }
      },
      "tableRow" => {
         let trailing = trailing(object)?;
         // A switch, checkbox or radio reports its new state to onChange;
         // anything else runs onPress.
         let changes = matches!(
            trailing,
            Trailing::Switch(_) | Trailing::Checkbox(_) | Trailing::Radio(_)
         );
         if changes {
            keep(callbacks, "onChange")?;
         }
         keep(callbacks, "onPress")?;
         PageKind::TableRow {
            label: string(object, "label")?.unwrap_or_default(),
            sub_label: string(object, "subLabel")?,
            icon: icon(ctx, plugin, object)?,
            trailing,
            danger: flag(object, "danger")?,
            disabled: flag(object, "disabled")?,
         }
      },
      "button" => {
         keep(callbacks, "onPress")?;
         PageKind::DesignButton {
            text:     string(object, "text")?.unwrap_or_default(),
            icon:     icon(ctx, plugin, object)?,
            variant:  match string(object, "variant")?.as_deref() {
               Some("secondary") => ButtonVariant::Secondary,
               Some("tertiary") => ButtonVariant::Tertiary,
               Some("destructive") => ButtonVariant::Destructive,
               _ => ButtonVariant::Primary,
            },
            size:     match string(object, "size")?.as_deref() {
               Some("sm") => ButtonSize::Small,
               Some("lg") => ButtonSize::Large,
               _ => ButtonSize::Medium,
            },
            disabled: flag(object, "disabled")?,
            grow:     flag(object, "grow")?,
         }
      },
      "input" => {
         keep(callbacks, "onChange")?;
         PageKind::Input {
            text:        string(object, "value")?.unwrap_or_default(),
            placeholder: string(object, "placeholder")?.unwrap_or_default(),
            search:      flag(object, "search")?,
            multiline:   flag(object, "multiline")?,
         }
      },
      "image" => {
         let url = string(object, "url")?.unwrap_or_default();
         if !image_allowed(ctx, plugin, &url) {
            return Err(Exception::throw_type(
               ctx,
               "images off Discord's CDN need http on the plugin's // @permissions line",
            ));
         }
         PageKind::Image {
            url,
            width: object.get::<_, Option<u32>>("width")?.unwrap_or(48),
            height: object.get::<_, Option<u32>>("height")?.unwrap_or(48),
         }
      },
      "icon" => {
         match icon(ctx, plugin, object)? {
            Some(icon) => PageKind::Icon(icon),
            None => PageKind::Divider,
         }
      },
      "divider" => PageKind::Divider,
      other => {
         return Err(Exception::throw_type(
            ctx,
            &format!(
               "openPage: unknown node type {other:?}, expected column, row, scroll, text, group, \
                tableRow, button, input, image, icon or divider"
            ),
         ));
      },
   };
   let mut children = Vec::new();
   if let Some(kids) = object.get::<_, Option<Vec<Object<'js>>>>("children")? {
      for kid in &kids {
         children.push(tree_node(ctx, plugin, kid, callbacks, next)?);
      }
   }
   Ok(PageNode {
      key,
      kind,
      children,
   })
}
