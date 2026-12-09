//! Builds, rerenders and closes phoenix's pages on the navigator.

use std::collections::HashMap;

use phoenix_ui_mobile::{
   Op,
   Prop,
   Props,
   motion,
   prop,
   templates,
};
use phoenix_wire::Value;

use crate::settings::{
   Field,
   Job,
   Page,
   PageKind,
   Press,
   Settings,
   Slot,
   TITLE,
   code::{
      code_sections,
      code_spans,
   },
   console::{
      console_sections,
      log_lines,
   },
   FilterPage,
   layout::{
      self,
      add_button,
      advanced_sections,
      browse_sections,
      entry_section,
      header_gear,
      main_sections,
      plugins_sections,
      theme_colors_sections,
      theme_fonts_sections,
      theme_icons_sections,
      themes_sections,
   },
   plugin::plugin_sections,
   tree::{
      Tree,
      same_shape,
      text,
   },
};

/// Ids Phoenix's captured page layout uses for the parts phoenix fills in.
const PAGE_HEADER_SPACER: u32 = 0x4E1;
const PAGE_CONTENT: u32 = 0x4E4;
const PAGE_HEADER: u32 = 0x562;
const PAGE_BACK: u32 = 0x565;
const PAGE_TITLE: u32 = 0x56A;

/// Phoenix keys a view's portal by its id over this bit.
const PORTAL: i32 = 0x7000_0000;

/// `word` with a captured slot replaced by the slot it is rebound to, the
/// innermost subtree first, and a captured view's portal by its new one.
fn rebound(word: i32, remap: &[Vec<(i32, i32)>], portal: Option<(i32, i32)>) -> i32 {
   if let Some((from, to)) = portal
      && word == from
   {
      return to;
   }
   remap
      .iter()
      .rev()
      .find_map(|pairs| pairs.iter().find(|(from, _)| *from == word).map(|(_, to)| *to))
      .unwrap_or(word)
}

/// Rebinds the slots and portal in a captured `worklet`, `viewMotion` or
/// `portalSlot` value.
fn rebind(value: &mut Value, remap: &[Vec<(i32, i32)>], portal: Option<(i32, i32)>) {
   match value {
      Value::Words(words) => {
         for word in words {
            *word = rebound(*word, remap, portal);
         }
      },
      Value::Arr(items) => {
         for item in items {
            match item {
               Value::I32(word) => *word = rebound(*word, remap, portal),
               Value::I64(word) => {
                  if let Ok(small) = i32::try_from(*word) {
                     *word = i64::from(rebound(small, remap, portal));
                  }
               },
               _ => {},
            }
         }
      },
      _ => {},
   }
}

impl Settings {
   pub fn page_index(&self) -> usize {
      self.screen.as_ref().map_or(0, |screen| {
         (screen.rust_pages().map_or(0, <[i32]>::len) + screen.stack.len()).saturating_sub(1)
      })
   }

   pub fn build(&mut self, tree: &mut Tree, inherited: Option<Press>, ops: &mut Vec<Op>) -> i32 {
      let press = tree.press.or(inherited);
      let program = tree.program.map(|native| {
         let count = i32::try_from(native.slots.len()).unwrap_or(0);
         let (first, _) = self.slots.reserve(count);
         self
            .remap
            .push(native.slots.iter().copied().zip(first..).collect());
         (native, first, count)
      });
      let kids = tree
         .kids
         .iter_mut()
         .map(|kid| self.build(kid, press, ops))
         .collect::<Vec<i32>>();
      tree.id = self.next_id;
      self.next_id += 1;
      if let Some(press) = press {
         self.handlers.insert(tree.id, press);
      }
      let mut props = tree.props.clone();
      if !self.remap.is_empty() {
         let portal = tree.src.and_then(|src| i32::try_from(src).ok()).map(|src| {
            (PORTAL | src, PORTAL | tree.id)
         });
         for (_, value) in &mut props {
            rebind(value, &self.remap, portal);
         }
      }
      let enter = program.map(|(native, first, count)| {
         self.slots.own(tree.id, first, count);
         let mut words = native.enter.clone();
         for word in &mut words {
            *word = rebound(*word, &self.remap, None);
         }
         self.remap.pop();
         words
      });
      let motion = tree.animate.as_ref().map(|animate| {
         let (first, reused) = self.slots.take(tree.id, animate.worklet.slot_count());
         let bound = animate.worklet.bind(first);
         props.push(bound.prop());
         let start = if animate.flipped {
            &animate.other
         } else {
            &tree.props
         };
         let mut commands = bound.rest(start);
         if reused {
            commands.extend(bound.pin(start, animate.spring));
         }
         if animate.flipped {
            commands.extend(bound.spring(start, &tree.props, animate.spring));
         }
         commands
      });
      ops.push(Op::Create {
         id: tree.id,
         kind: tree.kind.clone(),
         props,
      });
      if let Some(commands) = motion {
         self.motion.extend(motion::words(&commands));
      }
      if let Some(words) = enter {
         self.motion.extend(words);
      }
      if !kids.is_empty() {
         ops.push(Op::Children {
            id:  tree.id,
            ids: kids,
         });
      }
      tree.id
   }

   pub fn forget(&mut self, ids: &[i32]) {
      for id in ids {
         self.handlers.remove(id);
         self.slots.release(*id);
         self.log_rows.remove(id);
      }
   }

   fn navigator_ops(&self) -> Vec<Op> {
      let Some(screen) = &self.screen else {
         return Vec::new();
      };
      let Some(navigator) = screen.navigator_id() else {
         return Vec::new();
      };
      let mut ids = screen.rust_pages().unwrap_or_default().to_vec();
      ids.extend(screen.stack.iter().map(|page| page.root));
      vec![Op::Children { id: navigator, ids }, Op::Update {
         id:    navigator,
         props: vec![(
            Prop::INDEX,
            Value::I32(i32::try_from(self.page_index()).unwrap_or(i32::MAX)),
         )],
      }]
   }

   fn slots(&self) -> impl Iterator<Item = (i32, Slot)> + '_ {
      self
         .screen
         .iter()
         .flat_map(|screen| &screen.stack)
         .flat_map(|page| page.slots.iter().copied())
   }

   pub fn field(&self, node: i32) -> Option<Field> {
      self.slots().find_map(|(id, slot)| {
         match slot {
            Slot::Input(field) if id == node => Some(field),
            _ => None,
         }
      })
   }

   /// Fills every open console's log box with the current lines.
   // ponytail: rebuilds all lines per refresh (refreshes coalesce through
   // LOG_QUEUED); prepend only the new lines if this ever shows up in a trace.
   fn log_ops(&mut self) -> Vec<Op> {
      let boxes = self
         .slots()
         .filter(|(_, slot)| *slot == Slot::Log)
         .map(|(id, _)| id)
         .collect::<Vec<i32>>();
      let mut ops = Vec::new();
      for log_box in boxes {
         let mut lines = log_lines();
         let ids = lines
            .iter_mut()
            .map(|line| self.build(line, None, &mut ops))
            .collect::<Vec<i32>>();
         let old = self
            .log_rows
            .insert(log_box, ids.clone())
            .unwrap_or_default();
         if let Some(page) = self.screen.as_mut().and_then(|screen| {
            screen
               .stack
               .iter_mut()
               .find(|page| page.slots.contains(&(log_box, Slot::Log)))
         }) {
            page.ids.retain(|id| !old.contains(id));
            page.ids.extend(&ids);
         }
         ops.push(Op::Children { id: log_box, ids });
         if !old.is_empty() {
            self.forget(&old);
            ops.push(Op::Delete { ids: old });
         }
      }
      ops
   }

   /// Rerenders after `field` was submitted, and empties it if the submit
   /// took what was typed (a failure puts the draft back).
   fn cleared_after(&mut self, field: Field) -> Vec<Op> {
      let mut ops = self.rerender_all(None);
      if !self.drafts.contains_key(&field) {
         ops.extend(self.clear_ops(field));
      }
      ops
   }

   /// Empties the inputs that hold `field`. `forceValue` rather than `value`,
   /// which the host ignores while the keyboard has edits in flight.
   fn clear_ops(&mut self, field: Field) -> Vec<Op> {
      let inputs = self
         .slots()
         .filter(|(_, slot)| *slot == Slot::Input(field))
         .map(|(id, _)| id)
         .collect::<Vec<i32>>();
      inputs
         .into_iter()
         .map(|id| {
            self.force_seq += 1;
            Op::Update {
               id,
               props: vec![(
                  prop!("forceValue"),
                  Value::Obj(vec![
                     (prop!("seq").key(), Value::I64(self.force_seq)),
                     (prop!("text").key(), text("")),
                     (prop!("start").key(), Value::I32(0)),
                     (prop!("end").key(), Value::I32(0)),
                  ]),
               )],
            }
         })
         .collect()
   }

   pub fn run(&mut self, job: Job) -> Vec<Op> {
      match job {
         Job::Draft(field, draft) => {
            let mut ops = match field {
               Field::Code(_) => {
                  self
                     .slots()
                     .filter(|(_, slot)| *slot == Slot::Input(field))
                     .map(|(id, _)| {
                        Op::Update {
                           id,
                           props: vec![(prop!("valueSpans"), code_spans(&draft))],
                        }
                     })
                     .collect()
               },
               _ => Vec::new(),
            };
            self.drafts.insert(field, draft);
            // The search bars filter as they change, and the Add repository
            // button dims while its field is empty.
            if matches!(field, Field::SearchPlugins | Field::SearchBrowse) {
               ops.extend(self.rerender_all(None));
            }
            ops
         },
         Job::Log => self.log_ops(),
         Job::ThemeChanged => self.theme_changed(),
         Job::Submit(Field::Eval) => {
            let mut ops = self.log_ops();
            ops.extend(self.clear_ops(Field::Eval));
            ops
         },
         Job::Submit(Field::Code(_) | Field::SearchPlugins | Field::SearchBrowse)
         | Job::Press(
            Press::PickFile
            | Press::OpenSite
            | Press::Measure
            | Press::CheckUpdates
            | Press::CopyId(_)
            | Press::EnterRecovery
            | Press::CopyCaptures
            | Press::EmojiPacks
            | Press::OpenAuthor(..),
         ) => Vec::new(),
         Job::Refresh
         | Job::Press(
            Press::SaveCode(_)
            | Press::Reload(_)
            | Press::ReloadAll
            | Press::ClearCaptures
            | Press::PickColors(_)
            | Press::PickIconPack(_)
            | Press::RemoveIconPack(_)
            | Press::AddIconPack
            | Press::PickFont(_)
            | Press::ImportFont
            | Press::ResetThemes
            | Press::ToggleTheming
            | Press::RefreshRepos
            | Press::RestoreRepo
            | Press::StartDiscordUpdate,
         )
         | Job::Picked(_)
         | Job::Submit(Field::Setting(..)) => self.rerender_all(None),
         // What was typed goes once it went through, as on Valenced; a
         // failure keeps it to fix.
         Job::Press(Press::AddRepo) => self.cleared_after(Field::AddRepo),
         Job::Submit(field @ (Field::Install | Field::AddRepo | Field::IconPack)) => {
            self.cleared_after(field)
         },
         // A repository menu's entries close it.
         Job::Press(
            Press::MoveRepo(..)
            | Press::RefreshRepo(_)
            | Press::CopyRepoUrl(_)
            | Press::ApplyUpdate,
         ) => {
            self.overlay = None;
            self.rerender_all(None)
         },
         Job::Press(Press::ReloadDiscord) => Vec::new(),
         Job::Press(Press::Show(overlay)) => {
            self.overlay = Some(overlay);
            self.rerender_all(None)
         },
         Job::Press(Press::CloseOverlay) => {
            self.overlay = None;
            self.rerender_all(None)
         },
         // A confirm may open the next dialog (the scanner's warning), which
         // stays.
         Job::Press(Press::Confirm(confirmed)) => {
            if self.overlay == Some(confirmed) {
               self.overlay = None;
            }
            self.rerender_all(None)
         },
         Job::Press(Press::ToggleFilter(filter)) => {
            let picked = &mut self.filters.plugins;
            if let Some(at) = picked.iter().position(|other| *other == filter) {
               picked.remove(at);
            } else {
               picked.push(filter);
            }
            self.rerender_all(None)
         },
         Job::Press(Press::Sort(sort)) => {
            self.filters.sort = sort;
            self.rerender_all(None)
         },
         Job::Press(Press::ToggleRepoFilter(index)) => {
            if let Some(repo) = phoenix_runtime::repos::list().into_iter().nth(index) {
               let hidden = &mut self.filters.hidden_repos;
               if let Some(at) = hidden.iter().position(|url| *url == repo.url) {
                  hidden.remove(at);
               } else {
                  hidden.push(repo.url);
               }
            }
            self.rerender_all(None)
         },
         Job::Press(press @ Press::ToggleMatchAll) => {
            self.filters.match_all = !self.filters.match_all;
            self.rerender_all(Some(press))
         },
         Job::Press(press @ Press::ToggleReverse(page)) => {
            match page {
               FilterPage::Plugins => self.filters.reverse = !self.filters.reverse,
               FilterPage::Browse => self.filters.browse_reverse = !self.filters.browse_reverse,
            }
            self.rerender_all(Some(press))
         },
         Job::Press(Press::OpenMain) => self.open_fresh(PageKind::Main),
         Job::Press(Press::OpenPlugins) => self.open_fresh(PageKind::Plugins),
         Job::Press(Press::OpenThemes) => self.open_fresh(PageKind::Themes),
         Job::Press(Press::OpenThemeColors) => self.open_fresh(PageKind::ThemeColors),
         Job::Press(Press::OpenThemeIcons) => self.open_fresh(PageKind::ThemeIcons),
         Job::Press(Press::OpenThemeFonts) => self.open_fresh(PageKind::ThemeFonts),
         Job::Press(Press::OpenAdvanced) => {
            self.install_status = None;
            self.open_fresh(PageKind::Advanced)
         },
         Job::Press(Press::OpenConsole) => {
            let mut ops = self.open_fresh(PageKind::Console);
            ops.extend(self.log_ops());
            ops
         },
         Job::Press(Press::OpenPlugin(index)) => self.open_fresh(PageKind::Plugin(index)),
         Job::Press(Press::OpenInstall) => {
            self.install_status = None;
            self.browse_kept.clear();
            self.open_fresh(PageKind::Install)
         },
         Job::Press(Press::EditCode(index)) => self.open_fresh(PageKind::Code(index)),
         Job::Press(Press::OpenDiscordUpdate) => self.open_fresh(PageKind::DiscordUpdate),
         Job::Press(
            press @ (Press::Toggle(_)
            | Press::Setting(..)
            | Press::Choose(..)
            | Press::ToggleStaff
            | Press::ToggleRemoteShell
            | Press::ToggleChannel
            | Press::ToggleRepo(_)
            | Press::ToggleHeld(_)
            | Press::ToggleAutoUpdate
            | Press::ToggleCapture),
         ) => self.rerender_all(Some(press)),
         Job::Press(Press::Back) => {
            self.overlay = None;
            self.close_top()
         },
         Job::NavigateTo(index) => {
            self.overlay = None;
            let mut ops = Vec::new();
            while self
               .screen
               .as_ref()
               .is_some_and(|screen| !screen.stack.is_empty())
               && self.page_index() > index
            {
               ops.extend(self.close_top());
            }
            ops
         },
      }
   }

   /// Closes the open sheet or dialog, then opens `kind` over the top page.
   fn open_fresh(&mut self, kind: PageKind) -> Vec<Op> {
      let mut ops = Vec::new();
      if self.overlay.take().is_some() {
         ops.extend(self.rerender_all(None));
      }
      ops.extend(self.open_page(kind));
      ops
   }

   /// A page's sections, with the open sheet or dialog after them when the
   /// page is on top.
   fn render(&self, kind: PageKind) -> (String, Vec<Tree>) {
      let (title, mut sections) = self.render_page(kind);
      let top = self
         .screen
         .as_ref()
         .and_then(|screen| screen.stack.last())
         .map(|page| page.kind);
      if top == Some(kind)
         && let Some(overlay) = self.overlay
         && let Some(tree) = layout::overlay(overlay, &self.plugins, &self.filters)
      {
         sections.push(tree);
      }
      (title, sections)
   }

   fn draft(&self, field: Field) -> &str {
      self.drafts.get(&field).map_or("", String::as_str)
   }

   fn render_page(&self, kind: PageKind) -> (String, Vec<Tree>) {
      match kind {
         PageKind::Main => (TITLE.to_owned(), main_sections()),
         PageKind::Themes => ("Themes".to_owned(), themes_sections()),
         PageKind::ThemeColors => ("Colors".to_owned(), theme_colors_sections()),
         PageKind::ThemeIcons => {
            ("Icons".to_owned(), theme_icons_sections(self.draft(Field::IconPack)))
         },
         PageKind::ThemeFonts => ("Fonts".to_owned(), theme_fonts_sections()),
         PageKind::Plugins => {
            (
               "Plugins".to_owned(),
               plugins_sections(&self.plugins, &self.filters, self.draft(Field::SearchPlugins)),
            )
         },
         PageKind::Advanced => {
            (
               "Advanced".to_owned(),
               advanced_sections(self.draft(Field::AddRepo), self.draft(Field::Install)),
            )
         },
         PageKind::Console => ("Console".to_owned(), console_sections()),
         PageKind::Install => {
            (
               "Browse Plugins".to_owned(),
               browse_sections(
                  &self.plugins,
                  &self.filters,
                  self.draft(Field::SearchBrowse),
                  &self.browse_kept,
               ),
            )
         },
         PageKind::Code(index) => {
            let source = self.drafts.get(&Field::Code(index)).map(String::as_str);
            let name = self
               .plugins
               .get(index)
               .map_or("plugin", |plugin| plugin.name.as_str());
            ("Edit code".to_owned(), code_sections(index, name, source))
         },
         PageKind::Plugin(index) => {
            self.plugins.get(index).map_or_else(
               || ("Plugin".to_owned(), Vec::new()),
               |plugin| {
                  (
                     layout::display_name(&plugin.name),
                     plugin_sections(index, plugin),
                  )
               },
            )
         },
         PageKind::DiscordUpdate => {
            #[cfg(target_os = "android")]
            let sections = super::updater::sections();
            #[cfg(not(target_os = "android"))]
            let sections = Vec::new();
            ("Discord update".to_owned(), sections)
         },
      }
   }

   fn build_sections(&mut self, sections: &mut [Tree], ops: &mut Vec<Op>) -> (Vec<i32>, Vec<i32>) {
      let roots = sections
         .iter_mut()
         .map(|section| self.build(section, None, ops))
         .collect();
      let ids = sections.iter().flat_map(Tree::ids).collect();
      (roots, ids)
   }

   /// Rebuilds every open page. The switches `flipped` targets spring from
   /// their old state.
   fn rerender_all(&mut self, flipped: Option<Press>) -> Vec<Op> {
      let kinds = self.screen.as_ref().map_or_default(|screen| {
         screen
            .stack
            .iter()
            .map(|page| page.kind)
            .collect::<Vec<PageKind>>()
      });
      let mut ops = Vec::new();
      for (position, kind) in kinds.into_iter().enumerate() {
         // Rebuilding these would drop what is being typed into them.
         if matches!(kind, PageKind::Console | PageKind::Code(_)) {
            continue;
         }
         let (_, mut sections) = self.render(kind);
         self.apply_drafts(&mut sections);
         // Sections that keep their layout update in place and spring the
         // flipped switch, so they do not flicker and a search bar keeps its
         // keyboard. Only the others are rebuilt.
         let old = self
            .screen
            .as_mut()
            .and_then(|screen| screen.stack.get_mut(position))
            .map_or_default(|page| std::mem::take(&mut page.trees));
         let mut stale = Vec::new();
         let mut rebuilt = old.len() != sections.len();
         let mut roots = Vec::with_capacity(sections.len());
         for (at, section) in sections.iter_mut().enumerate() {
            match old.get(at) {
               Some(previous) => {
                  rebuilt |= self.reconcile(previous, section, None, flipped, &mut ops, &mut stale);
               },
               None => {
                  if let Some(press) = flipped {
                     section.flip(press, false);
                  }
                  self.build(section, None, &mut ops);
               },
            }
            roots.push(section.id);
         }
         for previous in old.iter().skip(sections.len()) {
            stale.extend(previous.ids());
         }
         let ids = sections.iter().flat_map(Tree::ids).collect::<Vec<i32>>();
         let Some(page) = self
            .screen
            .as_mut()
            .and_then(|screen| screen.stack.get_mut(position))
         else {
            continue;
         };
         page.slots = sections.iter().flat_map(Tree::slots).collect();
         page.trees = sections;
         let previous = std::mem::replace(&mut page.sections, ids.clone());
         page.ids.retain(|id| !previous.contains(id));
         page.ids.extend(ids);
         if rebuilt {
            ops.push(Op::Children {
               id:  page.content,
               ids: roots,
            });
         }
         if !stale.is_empty() {
            self.forget(&stale);
            ops.push(Op::Delete { ids: stale });
         }
      }
      ops.extend(self.patch_entry());
      ops
   }

   /// Makes the built `old` show `new`, keeping every node it can so a field
   /// being typed into keeps its keyboard: a node of the same shape updates in
   /// place, one of the same kind keeps its id and reconciles its children,
   /// and anything else is built anew. Returns whether `new` got another id,
   /// which its parent must reattach.
   fn reconcile(
      &mut self,
      old: &Tree,
      new: &mut Tree,
      inherited: Option<Press>,
      flipped: Option<Press>,
      ops: &mut Vec<Op>,
      stale: &mut Vec<i32>,
   ) -> bool {
      if same_shape(old, new) {
         self.patch(old, new, ops);
         return false;
      }
      let keeps = old.kind == new.kind
         && old.slot == new.slot
         && old.animate.is_none()
         && new.animate.is_none()
         && old
            .props
            .iter()
            .all(|(key, _)| new.props.iter().any(|(k, _)| k == key));
      if !keeps {
         if let Some(press) = flipped {
            new.flip(press, false);
         }
         self.build(new, inherited, ops);
         stale.extend(old.ids());
         return true;
      }
      new.id = old.id;
      let changed = new
         .props
         .iter()
         .filter(|(key, value)| !old.props.iter().any(|(k, v)| k == key && v == value))
         .cloned()
         .collect::<Props>();
      if !changed.is_empty() {
         ops.push(Op::Update {
            id:    old.id,
            props: changed,
         });
      }
      let press = new.press.or(inherited);
      let mut reattach = old.kids.len() != new.kids.len();
      for (at, kid) in new.kids.iter_mut().enumerate() {
         match old.kids.get(at) {
            Some(previous) => {
               reattach |= self.reconcile(previous, kid, press, flipped, ops, stale);
            },
            None => {
               if let Some(flip) = flipped {
                  kid.flip(flip, false);
               }
               self.build(kid, press, ops);
            },
         }
      }
      for previous in old.kids.iter().skip(new.kids.len()) {
         stale.extend(previous.ids());
      }
      if reattach {
         ops.push(Op::Children {
            id:  new.id,
            ids: new.kids.iter().map(|kid| kid.id).collect(),
         });
      }
      self.bind(new, inherited);
      false
   }

   /// Points `tree`'s handlers at its presses, after a reconcile kept nodes
   /// whose press changed.
   fn bind(&mut self, tree: &Tree, inherited: Option<Press>) {
      let press = tree.press.or(inherited);
      match press {
         Some(press) => {
            self.handlers.insert(tree.id, press);
         },
         None => {
            self.handlers.remove(&tree.id);
         },
      }
      for kid in &tree.kids {
         self.bind(kid, press);
      }
   }

   /// Updates the Rusty section in Settings, like its enabled count.
   fn patch_entry(&mut self) -> Vec<Op> {
      let mut new = entry_section(&self.plugins);
      let Some(old) = self
         .screen
         .as_mut()
         .and_then(|screen| screen.rows.as_mut())
         .and_then(|rows| rows.entry.tree.take())
      else {
         return Vec::new();
      };
      let mut ops = Vec::new();
      let kept = if same_shape(&old, &new) {
         self.patch(&old, &mut new, &mut ops);
         new
      } else {
         old
      };
      if let Some(rows) = self.screen.as_mut().and_then(|screen| screen.rows.as_mut()) {
         rows.entry.tree = Some(kept);
      }
      ops
   }

   /// Gives `new` the ids of `old` (same shape) and sends what changed.
   fn patch(&mut self, old: &Tree, new: &mut Tree, ops: &mut Vec<Op>) {
      new.id = old.id;
      if let Some(animate) = &new.animate {
         if old.props != new.props
            && let Some(&(first, _)) = self.slots.owned.get(&old.id)
         {
            let commands =
               animate
                  .worklet
                  .bind(first)
                  .spring(&old.props, &new.props, animate.spring);
            self.motion.extend(motion::words(&commands));
         }
      } else {
         let typed = matches!(new.slot, Some(Slot::Input(_)));
         let changed = new
            .props
            .iter()
            .filter(|(key, _)| !(typed && *key == Prop::VALUE))
            .filter(|(key, value)| !old.props.iter().any(|(k, v)| k == key && v == value))
            .cloned()
            .collect::<Props>();
         if !changed.is_empty() {
            ops.push(Op::Update {
               id:    old.id,
               props: changed,
            });
         }
      }
      for (old, new) in old.kids.iter().zip(&mut new.kids) {
         self.patch(old, new, ops);
      }
   }

   /// Restores unsubmitted text when a page with inputs is rebuilt.
   fn apply_drafts(&self, trees: &mut [Tree]) {
      fn apply(tree: &mut Tree, drafts: &HashMap<Field, String>) {
         if let Some(Slot::Input(field)) = tree.slot
            && let Some(draft) = drafts.get(&field)
         {
            tree.set(Prop::VALUE, Some(text(draft)));
            if matches!(field, Field::Code(_)) {
               tree.set(prop!("valueSpans"), Some(code_spans(draft)));
            }
         }
         for kid in &mut tree.kids {
            apply(kid, drafts);
         }
      }

      for tree in trees {
         apply(tree, &self.drafts);
      }
   }

   fn open_page(&mut self, kind: PageKind) -> Vec<Op> {
      let Some(screen) = &self.screen else {
         return Vec::new();
      };
      if screen.rust_pages().is_none() {
         log::warn!("settings: no navigator pages known yet");
         return Vec::new();
      }
      let header = screen.header.clone();
      let (title, mut sections) = self.render(kind);
      self.apply_drafts(&mut sections);
      let title = title.as_str();

      let mut page = Tree::from_template(&templates().page);
      page.set(Prop::PANE_TITLE, Some(text(title)));
      if let Some(title_node) = page.find(PAGE_TITLE) {
         title_node.set(Prop::TEXT, Some(text(title)));
      }
      if let Some(header) = header {
         let value = |key: Prop| {
            header
               .iter()
               .find(|(existing, _)| *existing == key)
               .map(|(_, value)| value.clone())
         };
         let height = value(Prop::HEIGHT);
         if let Some(node) = page.find(PAGE_HEADER) {
            for key in [Prop::PADDING, Prop::HEIGHT] {
               if let Some(found) = value(key) {
                  node.set(key, Some(found));
               }
            }
         }
         if let (Some(node), Some(height)) = (page.find(PAGE_HEADER_SPACER), height) {
            node.set(Prop::HEIGHT, Some(height));
         }
      }
      if let Some(back) = page.find(PAGE_BACK) {
         back.set(Prop::ACCESSIBILITY_LABEL, Some(text("Back")));
         back.press = Some(Press::Back);
      }
      if let Some(content) = page.find(PAGE_CONTENT) {
         content.kids = sections;
      }
      if kind == PageKind::Plugins {
         if let Some(header) = page.find(PAGE_HEADER) {
            header.kids.push(header_gear());
         }
         // `page > frame > [header, divider, scroll, bar]`: the button floats
         // over the scroll at the frame's bottom end.
         if let Some(frame) = page
            .kids
            .first_mut()
            .and_then(|outer| outer.kids.first_mut())
         {
            frame.kids.push(add_button());
         }
      }

      let mut ops = Vec::new();
      let root = self.build(&mut page, None, &mut ops);
      let ids = page.ids();
      let slots = page.slots();
      let Some(content) = page.find(PAGE_CONTENT) else {
         log::warn!("settings: the page layout has no content node");
         return Vec::new();
      };
      let sections = content.kids.iter().flat_map(Tree::ids).collect();
      let trees = std::mem::take(&mut content.kids);
      let content = content.id;
      if let Some(screen) = &mut self.screen {
         screen.stack.push(Page {
            root,
            ids,
            kind,
            content,
            sections,
            slots,
            trees,
         });
      }
      ops.extend(self.navigator_ops());
      ops
   }

   /// Rebuilds the injected row and open pages after Phoenix redraws Settings
   /// in another theme.
   fn theme_changed(&mut self) -> Vec<Op> {
      let mut ops = self.replace_entry();
      let kinds = self.screen.as_ref().map_or_default(|screen| {
         screen
            .stack
            .iter()
            .map(|page| page.kind)
            .collect::<Vec<PageKind>>()
      });
      while self
         .screen
         .as_ref()
         .is_some_and(|screen| !screen.stack.is_empty())
      {
         ops.extend(self.close_top());
      }
      let console_open = kinds.contains(&PageKind::Console);
      for kind in kinds {
         ops.extend(self.open_page(kind));
      }
      if console_open {
         ops.extend(self.log_ops());
      }
      ops
   }

   fn replace_entry(&mut self) -> Vec<Op> {
      let Some((list, mut ids, search, old)) = self.screen.as_ref().and_then(|screen| {
         let rows = screen.rows.as_ref()?;
         Some((
            screen.list,
            rows.rust.clone(),
            rows.search,
            rows.entry.ids.clone(),
         ))
      }) else {
         return Vec::new();
      };
      let (entry, mut ops) = self.entry_ops();
      let at = usize::from(search.is_some() && ids.first() == search.as_ref());
      ids.insert(at, entry.root);
      if let Some(rows) = self.screen.as_mut().and_then(|screen| screen.rows.as_mut()) {
         rows.entry = entry;
      }
      ops.push(Op::Children { id: list, ids });
      self.forget(&old);
      ops.push(Op::Delete { ids: old });
      ops
   }

   fn close_top(&mut self) -> Vec<Op> {
      let Some(page) = self.screen.as_mut().and_then(|screen| screen.stack.pop()) else {
         return Vec::new();
      };
      self.forget(&page.ids);
      let mut ops = self.navigator_ops();
      ops.push(Op::Delete { ids: page.ids });
      ops
   }
}
