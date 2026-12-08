//! A plugin's page: its switch, settings, actions and info.

use phoenix_runtime::{
   Control,
   PluginInfo,
   PluginState,
};
use crate::settings::{
   Field,
   ICON_PLUGIN,
   Press,
   cards::{
      column,
      pill,
      row,
   },
   layout::danger_pill,
   rows::{
      InputKind,
      button_row,
      notice_section,
      section,
      select_row,
      switch_row,
      text_field,
      value_row,
   },
   tree::Tree,
};

pub fn plugin_sections(index: usize, plugin: &PluginInfo) -> Vec<Tree> {
   let (subtitle, status) = match &plugin.state {
      PluginState::Unsupported { .. } => (None, "Unsupported"),
      PluginState::Failed(error) => (Some(format!("Failed: {error}")), "failed"),
      PluginState::On => (None, "running"),
      PluginState::Off => (None, "off"),
   };
   let (rows, fields) = setting_controls(index, plugin);
   let switch = if plugin.state.supported() {
      switch_row(
         Some(ICON_PLUGIN),
         "Enabled",
         subtitle.as_deref(),
         plugin.state.is_on(),
         Press::Toggle(index),
         Press::Toggle(index),
      )
   } else {
      value_row("Enabled", "Unsupported")
   };
   let mut sections = vec![section("", vec![switch])];
   if !rows.is_empty() {
      sections.push(section("Settings", rows));
   }
   sections.extend(fields);
   // Valenced's action buttons, side by side.
   let mut actions = vec![pill("Edit code", Press::EditCode(index))];
   if plugin.state.supported() {
      actions.push(pill("Reload", Press::Reload(index)));
   }
   if plugin.installed {
      actions.push(danger_pill("Uninstall", Press::Uninstall(index)));
   }
   sections.push(column(0.0, vec![row(10.0, actions)]));
   let repository = phoenix_runtime::repos::sources()
      .get(&plugin.name)
      .map(|url| phoenix_runtime::repos::label(url))
      .unwrap_or_else(|| {
         if plugin.installed {
            "a file, a link or Rusty's catalog".to_owned()
         } else {
            "bundled with Rusty".to_owned()
         }
      });
   let mut updates = vec![value_row("Repository", &repository)];
   if let Some(version) = &plugin.header.version {
      updates.push(value_row("Version", version));
   }
   sections.push(section("Updates", updates));
   let mut info = vec![value_row("ID", &plugin.name)];
   if let Some(author) = &plugin.header.author {
      info.push(value_row("Author", author));
   }
   info.push(value_row("Status", status));
   let permissions = if plugin.permissions.is_empty() {
      vec![value_row("Reaches", "its own settings and storage only")]
   } else {
      plugin
         .permissions
         .iter()
         .map(|permission| value_row(permission.label(), permission.summary()))
         .collect()
   };
   sections.push(section("Advanced", info));
   sections.push(section("Permissions", permissions));
   sections
}

fn setting_controls(index: usize, plugin: &PluginInfo) -> (Vec<Tree>, Vec<Tree>) {
   let mut rows = Vec::new();
   let mut fields = Vec::new();
   for (at, setting) in plugin.settings.iter().enumerate() {
      let press = Press::Setting(index, at);
      let description = setting.description.as_deref();
      let field = |value: &str, entry| {
         let input = text_field(
            Field::Setting(index, at),
            None,
            description.unwrap_or(""),
            value,
            entry,
         );
         section(&setting.title, vec![input])
      };
      match &setting.control {
         Control::Switch(on) => {
            rows.push(switch_row(
               None,
               &setting.title,
               description,
               *on,
               press,
               press,
            ));
         },
         Control::Button => {
            let mut row = button_row(&setting.title, ICON_PLUGIN, Some(press), false);
            if let Some(inner) = row.kids.first_mut() {
               inner.kids.remove(0);
            }
            rows.push(row);
         },
         Control::Notice { danger } => {
            fields.push(notice_section(
               &setting.title,
               description.unwrap_or(""),
               *danger,
            ));
         },
         Control::Text(current) => fields.push(field(current, InputKind::Text)),
         Control::Secret(current) => fields.push(field(current, InputKind::Secret)),
         Control::Number(number) => fields.push(field(&number.to_string(), InputKind::Number)),
         Control::Select { options, chosen } => {
            let rows = (0..)
               .zip(options)
               .map(|(option, choice)| {
                  select_row(
                     &choice.label,
                     choice.value == *chosen,
                     Press::Choose(index, at, option),
                  )
               })
               .collect();
            fields.push(section(&setting.title, rows));
         },
         Control::Multi { options, chosen } => {
            let rows = (0..)
               .zip(options)
               .map(|(option, choice)| {
                  select_row(
                     &choice.label,
                     chosen.contains(&choice.value),
                     Press::Choose(index, at, option),
                  )
               })
               .collect();
            fields.push(section(&setting.title, rows));
         },
      }
   }
   (rows, fields)
}
