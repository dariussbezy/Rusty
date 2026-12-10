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
      section_with_note,
      select_row,
      switch_row,
      text_field,
   },
   tree::Tree,
};

/// A plugin's settings page, like Valenced's: its settings only, in the
/// order the plugin lists them. Everything else is on the options sheet the
/// Plugins page opens.
pub fn plugin_sections(index: usize, plugin: &PluginInfo) -> Vec<Tree> {
   let mut sections = Vec::new();
   if let PluginState::Failed(error) = &plugin.state {
      sections.push(notice_section("Failed", error, true));
   }
   sections.extend(setting_sections(index, plugin));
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

/// Rows gathered under one heading until the next.
struct Group {
   title: String,
   note:  Option<String>,
   rows:  Vec<Tree>,
}

impl Group {
   /// Ends this group, starting the next under `title` with `note` under it.
   fn close(&mut self, sections: &mut Vec<Tree>, title: &str, note: Option<&str>) {
      let rows = std::mem::take(&mut self.rows);
      if !rows.is_empty() {
         sections.push(section_with_note(&self.title, rows, self.note.as_deref()));
      }
      title.clone_into(&mut self.title);
      self.note = note.map(str::to_owned);
   }
}

/// The settings in the plugin's order. Switches and buttons gather in groups
/// that each heading starts, like Discord's titled settings groups, and
/// fields, choices and notices are groups of their own.
fn setting_sections(index: usize, plugin: &PluginInfo) -> Vec<Tree> {
   let mut sections = Vec::new();
   let mut group = Group {
      title: "Settings".to_owned(),
      note:  None,
      rows:  Vec::new(),
   };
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
         Control::Heading => group.close(&mut sections, &setting.title, description),
         Control::Switch(on) => {
            group.rows.push(switch_row(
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
            group.rows.push(row);
         },
         Control::Notice { danger } => {
            group.close(&mut sections, "", None);
            sections.push(notice_section(
               &setting.title,
               description.unwrap_or(""),
               *danger,
            ));
         },
         Control::Text(current) => {
            group.close(&mut sections, "", None);
            sections.push(field(current, InputKind::Text));
         },
         Control::Secret(current) => {
            group.close(&mut sections, "", None);
            sections.push(field(current, InputKind::Secret));
         },
         Control::Number(number) => {
            group.close(&mut sections, "", None);
            sections.push(field(&number.to_string(), InputKind::Number));
         },
         Control::Select { options, chosen } => {
            group.close(&mut sections, "", None);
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
            sections.push(section_with_note(&setting.title, rows, description));
         },
         Control::Multi { options, chosen } => {
            group.close(&mut sections, "", None);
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
            sections.push(section_with_note(&setting.title, rows, description));
         },
      }
   }
   group.close(&mut sections, "", None);
   sections
}
