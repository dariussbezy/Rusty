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

/// A plugin's settings page, like Valenced's: its settings only. Everything
/// else is on the options sheet the Plugins page opens.
pub fn plugin_sections(index: usize, plugin: &PluginInfo) -> Vec<Tree> {
   let (rows, fields) = setting_controls(index, plugin);
   let mut sections = Vec::new();
   if let PluginState::Failed(error) = &plugin.state {
      sections.push(notice_section("Failed", error, true));
   }
   if !rows.is_empty() {
      sections.push(section("Settings", rows));
   }
   sections.extend(fields);
   if plugin.settings.is_empty() {
      sections.push(notice_section("No settings", "This plugin has nothing to set.", false));
   }
   let mut developer = vec![button_row(
      "Edit code",
      ICON_PLUGIN,
      Some(Press::EditCode(index)),
      true,
   )];
   if plugin.state.supported() {
      developer.push(button_row(
         "Reload",
         ICON_PLUGIN,
         Some(Press::Reload(index)),
         false,
      ));
   }
   sections.push(section("Developer", developer));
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
