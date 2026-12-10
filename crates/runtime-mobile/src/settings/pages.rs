//! The update card the pages share.

use phoenix_ui_mobile::{
   Prop,
   templates,
};

use crate::settings::{
   ICON_RELOAD,
   Press,
   cards::{
      BLURPLE,
      GREEN,
      badge,
      card,
      column,
      heading,
      label,
      line,
      pill,
   },
   theme::Color,
   tree::{
      Tree,
      text,
   },
};

/// The card for what can update: Rusty and its plugins. Plugins update
/// in-app; a new Rusty comes from Rusty Manager on Android and from a new IPA
/// on iOS.
pub fn updates_section() -> Option<Tree> {
   let item = rusty_item()?;
   let mut header = Tree::from_template(&templates().header);
   header.set(Prop::TEXT, Some(text("Updates")));
   Some(column(0.0, vec![header, card(vec![item])]))
}

fn rusty_item() -> Option<Tree> {
   let found = phoenix_runtime::update::found();
   let status = phoenix_runtime::update::status();
   let busy = phoenix_runtime::update::busy();
   let Some(update) = found else {
      // The line can be a success or a failure, so it gets the old warning
      // color under a neutral heading.
      let status = status?;
      return Some(column(12.0, vec![
         heading(
            badge(Color::Muted.argb(), 44.0, ICON_RELOAD),
            "Rusty",
            phoenix_runtime::update::VERSION,
            None,
         ),
         line(&status, Color::Warn.argb()),
      ]));
   };
   let title = update.loader.as_ref().map_or_else(
      || "Plugin updates".to_owned(),
      |version| format!("Rusty {version}"),
   );
   let plugins = summary(&update.plugins);
   let subtitle = if busy {
      status.clone().unwrap_or_else(|| "Updating...".to_owned())
   } else if update.loader.is_none() {
      plugins.unwrap_or_default()
   } else if cfg!(target_os = "android") {
      "Install it with Rusty Manager".to_owned()
   } else {
      "Install the new IPA over this one".to_owned()
   };
   let trailing = if busy {
      label("Updating", 14.0, 700, BLURPLE)
   } else if update.loader.is_none() {
      pill("Update", Press::ApplyUpdate)
   } else if cfg!(target_os = "android") {
      pill("Open", Press::OpenManager)
   } else {
      pill("Get", Press::OpenSite)
   };
   let mut kids = vec![heading(
      badge(GREEN, 44.0, ICON_RELOAD),
      &title,
      &subtitle,
      Some(trailing),
   )];
   if let Some(status) = status.filter(|_| !busy) {
      kids.push(line(&status, Color::Warn.argb()));
   }
   Some(column(12.0, kids))
}

/// "a, b and 3 more have updates".
fn summary(plugins: &[String]) -> Option<String> {
   match plugins {
      [] => None,
      [one] => Some(format!("{one} has an update")),
      [first, second] => Some(format!("{first} and {second} have updates")),
      [first, second, rest @ ..] => {
         Some(format!(
            "{first}, {second} and {} more have updates",
            rest.len()
         ))
      },
   }
}
