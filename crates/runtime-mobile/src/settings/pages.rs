//! The update card and the channel and developer sections the pages share.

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
      bar,
      card,
      column,
      divider,
      grow,
      heading,
      label,
      line,
      pill,
      row,
   },
   rows::{
      section,
      switch_row,
   },
   theme::Color,
   tree::{
      Tree,
      text,
   },
};

/// One card for what can update: Sunbird and its plugins, and on Android
/// Discord itself.
pub fn updates_section() -> Option<Tree> {
   let mut items = sunbird_item().into_iter().collect::<Vec<_>>();
   if let Some(discord) = discord_item() {
      if !items.is_empty() {
         items.push(divider());
      }
      items.push(discord);
   }
   if items.is_empty() {
      return None;
   }
   let mut header = Tree::from_template(&templates().header);
   header.set(Prop::TEXT, Some(text("Updates")));
   Some(column(0.0, vec![header, card(items)]))
}

fn sunbird_item() -> Option<Tree> {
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
   // The IPA is signed, so iOS takes a new loader only from a reinstall.
   let reinstall = cfg!(target_os = "ios") && update.loader.is_some();
   let subtitle = if busy {
      status.unwrap_or_else(|| "Updating...".to_owned())
   } else if reinstall {
      "Patch a new IPA on the site and install it over this one".to_owned()
   } else {
      let plugins = summary(&update.plugins);
      match (&update.loader, plugins) {
         (Some(_), Some(plugins)) => format!("New loader, and {plugins}"),
         (Some(_), None) => "A new loader, installed in-app".to_owned(),
         (None, plugins) => plugins.unwrap_or_default(),
      }
   };
   let trailing = if busy {
      label("Updating", 14.0, 700, BLURPLE)
   } else if reinstall {
      pill("Site", Press::OpenSite)
   } else {
      pill("Update", Press::ApplyUpdate)
   };
   let mut kids = vec![heading(
      badge(GREEN, 44.0, ICON_RELOAD),
      &title,
      &subtitle,
      Some(trailing),
   )];
   // Plugins update in place, so the site's full download is only for a
   // loader.
   if update.loader.is_some() && !busy && !reinstall {
      kids.push(row(8.0, vec![
         grow(label(
            "Or get the full download from the site",
            13.0,
            400,
            Color::Muted.argb(),
         )),
         pill("Site", Press::OpenSite),
      ]));
   }
   if let Some(status) = phoenix_runtime::update::status().filter(|_| !busy) {
      kids.push(line(&status, Color::Warn.argb()));
   }
   Some(column(12.0, kids))
}

/// The Stable/Prerelease switch. Android installs the other channel's loader
/// in-app; an iOS loader comes only with a new IPA from the site, which
/// patches stable, so iOS stays there.
pub fn channel_section() -> Option<Tree> {
   use phoenix_runtime::update::{
      self,
      Channel,
   };
   if !cfg!(target_os = "android") {
      return None;
   }
   let chosen = update::channel();
   let subtitle = match (chosen, Channel::of_build()) {
      (Channel::Stable, Channel::Stable) => {
         "Get Sunbird builds from the prerelease branch before they reach a release. They can \
          break, and switching back is one tap."
      },
      (Channel::Prerelease, Channel::Prerelease) => {
         "On prerelease builds. Turn this off, then tap Update to go back to Stable."
      },
      (Channel::Prerelease, Channel::Stable) => {
         "Tap Update above to install the prerelease loader."
      },
      (Channel::Stable, Channel::Prerelease) => "Tap Update above to go back to the stable loader.",
   };
   Some(section("Update channel", vec![switch_row(
      None,
      "Prerelease builds",
      Some(subtitle),
      chosen == Channel::Prerelease,
      Press::ToggleChannel,
      Press::ToggleChannel,
   )]))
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

/// Discord's own update, with its progress while it runs.
fn discord_item() -> Option<Tree> {
   #[cfg(target_os = "android")]
   {
      use crate::discord_update::State;
      let (title, subtitle, progress, pill_text) = match crate::discord_update::state() {
         State::Current => return None,
         State::Available(build) => {
            (
               format!("Discord {}", build.version_name),
               format!(
                  "Checked for Rusty \u{00B7} {} MB",
                  crate::discord_update::download_size(&build) >> 20
               ),
               None,
               "View",
            )
         },
         State::Running(build, progress) => {
            let step = progress
               .steps
               .get(progress.at)
               .map_or_default(|step| step.label.clone());
            (
               format!("Discord {}", build.version_name),
               format!("{step} \u{00B7} {}%", progress.percent()),
               Some(progress.fraction()),
               "View",
            )
         },
         State::Failed { build, .. } => {
            (
               format!("Discord {}", build.version_name),
               "The update failed".to_owned(),
               None,
               "Retry",
            )
         },
         State::Handed(build) => {
            (
               format!("Discord {}", build.version_name),
               "Ready to install".to_owned(),
               None,
               "Install",
            )
         },
      };
      let mut kids = vec![heading(
         badge(BLURPLE, 44.0, ICON_RELOAD),
         &title,
         &subtitle,
         Some(pill(pill_text, Press::OpenDiscordUpdate)),
      )];
      kids.extend(progress.map(|fraction| bar(fraction, 6.0, BLURPLE)));
      Some(column(12.0, kids))
   }
   #[cfg(not(target_os = "android"))]
   None
}

pub fn debug_section() -> Tree {
   let debug_rows = vec![
      switch_row(
         None,
         "Staff unlock",
         Some(if cfg!(target_os = "ios") {
            "Unlock Discord's staff settings and developer tools; relaunch Discord to apply"
         } else {
            "Grant the staff flag to unlock Discord experiments"
         }),
         phoenix_runtime::staff_enabled(),
         Press::ToggleStaff,
         Press::ToggleStaff,
      ),
      switch_row(
         None,
         "Remote debug shell",
         Some(
            "Listen on 127.0.0.1:4242 for ADB eval, logs & plugin hot-reload (adb forward \
             tcp:4242 tcp:4242)",
         ),
         phoenix_runtime::remote_shell_enabled(),
         Press::ToggleRemoteShell,
         Press::ToggleRemoteShell,
      ),
   ];
   section("Developer", debug_rows)
}
