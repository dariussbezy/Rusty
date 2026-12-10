//! `design`: Discord's own table groups, rows and buttons as page nodes. Each
//! is a `ui` node holding a [`PageKind`] the platforms draw with Discord's
//! components, so it goes in the same trees as any other node.

use wasmtime::component::Resource;

use crate::{
   ButtonSize,
   ButtonVariant,
   IconSpec,
   PageKind,
   Trailing,
   wasm::{
      Guest,
      bindings::sunbird::plugin::{
         design,
         ui,
      },
      imports::{
         Node,
         icon_uri,
      },
      lock,
      pages::{
         self,
         NodeData,
      },
   },
};

/// What a design node keeps as its `ui` component: an empty column, so
/// children go under it like under any container.
const fn container() -> ui::Component {
   ui::Component::Column(ui::Stack {
      gap:   ui::Space::None,
      align: ui::Align::Stretch,
      wrap:  false,
   })
}

fn trailing(trailing: design::Trailing) -> Trailing {
   match trailing {
      design::Trailing::None => Trailing::None,
      design::Trailing::Arrow => Trailing::Arrow,
      design::Trailing::Value(text) => Trailing::Value(text),
      design::Trailing::Switch(on) => Trailing::Switch(on),
      design::Trailing::Checkbox(on) => Trailing::Checkbox(on),
      design::Trailing::Radio(on) => Trailing::Radio(on),
   }
}

fn table_row(row: design::TableRow) -> PageKind {
   PageKind::TableRow {
      label:     row.label,
      sub_label: row.sub_label,
      icon:      row.icon.map(IconSpec::from),
      trailing:  trailing(row.trailing),
      danger:    row.danger,
      disabled:  row.disabled,
   }
}

fn button(button: design::ButtonSpec) -> PageKind {
   PageKind::DesignButton {
      text:     button.text,
      icon:     button.icon.map(IconSpec::from),
      variant:  match button.variant {
         design::ButtonVariant::Primary => ButtonVariant::Primary,
         design::ButtonVariant::Secondary => ButtonVariant::Secondary,
         design::ButtonVariant::Tertiary => ButtonVariant::Tertiary,
         design::ButtonVariant::Destructive => ButtonVariant::Destructive,
      },
      size:     match button.size {
         design::ButtonSize::Sm => ButtonSize::Small,
         design::ButtonSize::Md => ButtonSize::Medium,
         design::ButtonSize::Lg => ButtonSize::Large,
      },
      disabled: button.disabled,
      grow:     button.grow,
   }
}

/// Whether two design kinds are the same component, which a `set-*` keeps.
const fn same(a: &PageKind, b: &PageKind) -> bool {
   matches!(
      (a, b),
      (PageKind::Group { .. }, PageKind::Group { .. })
         | (PageKind::TableRow { .. }, PageKind::TableRow { .. })
         | (PageKind::DesignButton { .. }, PageKind::DesignButton { .. })
   )
}

impl Guest {
   /// Refuses an icon from a host the plugin may not load images from.
   fn icon_allowed(&self, icon: Option<&ui::Icon>) -> Result<(), ui::UiError> {
      match icon.and_then(icon_uri) {
         Some(uri) if !self.plugin.permissions.image(uri) => Err(ui::UiError::Refused),
         _ => Ok(()),
      }
   }

   fn design_node(&mut self, tag: u32, kind: PageKind) -> Result<Resource<Node>, ui::UiError> {
      let node = NodeData::new(tag, container());
      lock(&node).design = Some(kind);
      self
         .table
         .push(Node(node))
         .map_err(|_| ui::UiError::NotOnThisPlatform)
   }

   fn set_design(&mut self, node: &Resource<Node>, kind: PageKind) -> Result<(), ui::UiError> {
      let tree = self.tree(node)?;
      let mut data = lock(&tree);
      if !data.design.as_ref().is_some_and(|old| same(old, &kind)) {
         return Err(ui::UiError::WrongKind);
      }
      data.design = Some(kind);
      drop(data);
      pages::redraw(&tree);
      Ok(())
   }
}

impl design::Host for Guest {
   fn group(
      &mut self,
      tag: u32,
      title: Option<String>,
      description: Option<String>,
   ) -> Result<Resource<Node>, ui::UiError> {
      self.design_node(tag, PageKind::Group { title, description })
   }

   fn row(&mut self, tag: u32, row: design::TableRow) -> Result<Resource<Node>, ui::UiError> {
      self.icon_allowed(row.icon.as_ref())?;
      self.design_node(tag, table_row(row))
   }

   fn button(&mut self, tag: u32, spec: design::ButtonSpec) -> Result<Resource<Node>, ui::UiError> {
      self.icon_allowed(spec.icon.as_ref())?;
      self.design_node(tag, button(spec))
   }

   fn set_group(
      &mut self,
      node: Resource<Node>,
      title: Option<String>,
      description: Option<String>,
   ) -> Result<(), ui::UiError> {
      self.set_design(&node, PageKind::Group { title, description })
   }

   fn set_row(&mut self, node: Resource<Node>, row: design::TableRow) -> Result<(), ui::UiError> {
      self.icon_allowed(row.icon.as_ref())?;
      self.set_design(&node, table_row(row))
   }

   fn set_button(&mut self, node: Resource<Node>, spec: design::ButtonSpec) -> Result<(), ui::UiError> {
      self.icon_allowed(spec.icon.as_ref())?;
      self.set_design(&node, button(spec))
   }
}
