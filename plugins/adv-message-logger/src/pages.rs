//! Valenced's sub-pages on Phoenix's own page: History (search, filters,
//! saved searches), Compare edits, Colors, Ignored and Servers, built from
//! Rusty's `design` components: Discord's own table groups, rows and buttons,
//! like Valenced's `TableRowGroup`, `TableRow` and `Button`.

use std::{
   cell::{
      Cell,
      RefCell,
   },
   collections::HashMap,
};

use crate::{
   ColorSlot,
   FromJson,
   HistoryFilter,
   Hook,
   IGNORED,
   Item,
   SERVERS,
   SavedFilter,
   Target,
   ToJson,
   diff::{
      Part,
      diff,
   },
   exports::sunbird::plugin::ui_handler::Event,
   sunbird::plugin::{
      design::{
         self,
         ButtonSize,
         ButtonSpec,
         ButtonVariant,
         TableRow,
         Trailing,
      },
      host::{
         defer,
         now,
      },
      log::{
         Level,
         write,
      },
      regex::{
         Pattern,
         PatternFlags,
      },
      storage,
      ui::{
         Align,
         Choice,
         Component,
         Input,
         InputStyle,
         Mounted,
         Node,
         Scroll,
         Space,
         Stack,
         Text,
         TextStyle,
         choose,
         current_place,
         open_page,
         toast,
      },
   },
   time::{
      self,
      DAY,
   },
};

/// The page root, which gets `dismissed`.
const ROOT: u32 = 900;
/// The search box, kept across redraws so it keeps focus.
const SEARCH: u32 = 901;
/// Tags from here on name an [`Act`] of the drawn body.
const BASE: u32 = 1000;
const PAGE_SIZE: usize = 25;
const SAVED_LIMIT: usize = 20;

const RED: u32 = 0x00ED_4245;
const GREEN: u32 = 0x0023_A55A;

/// Valenced's color presets.
const PRESETS: [(&str, &str); 10] = [
   ("Red", "#ED4245"),
   ("Orange", "#F07B3E"),
   ("Gold", "#F1C40F"),
   ("Green", "#43B581"),
   ("Teal", "#1ABC9C"),
   ("Blue", "#3498DB"),
   ("Indigo", "#5865F2"),
   ("Purple", "#9B59B6"),
   ("Pink", "#EB459E"),
   ("Gray", "#80848E"),
];

#[derive(Clone, Copy)]
enum Field {
   Author,
   Channel,
   Server,
   From,
   To,
   SaveName,
}

/// What a node of the drawn body does when used.
#[derive(Clone)]
enum Act {
   Kind(&'static str),
   Range(&'static str),
   Place(&'static str),
   Sender(&'static str),
   Sort(&'static str),
   Has(&'static str),
   Case,
   Word,
   Regex,
   Filters,
   Clear,
   Save,
   Saved(usize),
   ByAuthor(String),
   ByChannel(Option<u64>),
   Details(u64, u64),
   More,
   Field(Field),
   Slot(Option<ColorSlot>),
   Preset(ColorSlot, &'static str),
   Hex(ColorSlot),
   UseHex(ColorSlot),
   Unignore(u64),
   IgnoreHere(bool),
   Server(u64),
   SelectAll,
   ClearShown,
}

struct History {
   filter:   HistoryFilter,
   items:    Vec<Item>,
   shown:    usize,
   expanded: bool,
   save:     String,
   channels: HashMap<u64, String>,
   guilds:   HashMap<u64, String>,
}

enum View {
   History(Box<History>),
   Diff(u64),
   Colors {
      slot:   Option<ColorSlot>,
      drafts: [String; 5],
   },
   Ignored,
   Servers {
      all:    Vec<(u64, String)>,
      search: String,
   },
}

struct Open {
   _mounted: Mounted,
   holder:   Node,
   body:     Option<Node>,
   acts:     Vec<Act>,
   view:     View,
}

thread_local! {
   static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
   static QUEUED: Cell<bool> = const { Cell::new(false) };
}

/// Hands out tags for the body being drawn.
#[derive(Default)]
struct Builder {
   acts: Vec<Act>,
}

impl Builder {
   fn tag(&mut self, act: Act) -> u32 {
      self.acts.push(act);
      BASE + u32::try_from(self.acts.len() - 1).unwrap_or(0)
   }

   /// A Discord table row; a newline in `text` starts its second line.
   fn row(&mut self, text: &str, act: Act, trailing: Trailing, danger: bool) -> Option<Node> {
      let tag = self.tag(act);
      table_row(tag, text, trailing, danger)
   }

   /// A row that opens something, with Discord's chevron.
   fn link(&mut self, text: &str, act: Act) -> Option<Node> {
      self.row(text, act, Trailing::Arrow, false)
   }

   /// A row that does something in place.
   fn action(&mut self, text: &str, act: Act) -> Option<Node> {
      self.row(text, act, Trailing::None, false)
   }

   fn radio(&mut self, text: &str, act: Act, picked: bool) -> Option<Node> {
      self.row(text, act, Trailing::Radio(picked), false)
   }

   fn toggle(&mut self, text: &str, act: Act, on: bool) -> Option<Node> {
      self.row(text, act, Trailing::Switch(on), false)
   }

   fn checkbox(&mut self, text: &str, act: Act, on: bool) -> Option<Node> {
      self.row(text, act, Trailing::Checkbox(on), false)
   }

   fn value(&mut self, text: &str, act: Act, value: &str) -> Option<Node> {
      self.row(text, act, Trailing::Value(value.to_owned()), false)
   }

   /// Discord's button, spread across its row like a page's main action.
   fn button(&mut self, text: &str, act: Act, variant: ButtonVariant) -> Option<Node> {
      let tag = self.tag(act);
      design::button(tag, &ButtonSpec {
         text: text.to_owned(),
         icon: None,
         variant,
         size: ButtonSize::Md,
         disabled: false,
         grow: true,
      })
      .inspect_err(|err| write(Level::Warn, &format!("page button: {err:?}")))
      .ok()
   }

   fn input(&mut self, act: Act, initial: &str, placeholder: &str) -> Option<Node> {
      let tag = self.tag(act);
      input(tag, initial, placeholder, InputStyle::Plain)
   }
}

fn table_row(tag: u32, text: &str, trailing: Trailing, danger: bool) -> Option<Node> {
   let (label, sub_label) = text
      .split_once('\n')
      .map_or((text, None), |(label, sub)| (label, Some(sub.to_owned())));
   design::row(tag, &TableRow {
      label: label.to_owned(),
      sub_label,
      icon: None,
      trailing,
      danger,
      disabled: false,
   })
   .inspect_err(|err| write(Level::Warn, &format!("page row: {err:?}")))
   .ok()
}

/// A row that only says something, like an empty list's note.
fn note(text: &str) -> Option<Node> {
   table_row(0, text, Trailing::None, false)
}

fn node(tag: u32, component: Component) -> Option<Node> {
   Node::create(tag, &component)
      .inspect_err(|err| write(Level::Warn, &format!("page node: {err:?}")))
      .ok()
}

fn column(gap: Space) -> Option<Node> {
   node(
      0,
      Component::Column(Stack {
         gap,
         align: Align::Stretch,
         wrap: false,
      }),
   )
}

fn label(value: &str, style: TextStyle) -> Option<Node> {
   colored(value, style, None)
}

fn colored(value: &str, style: TextStyle, color: Option<u32>) -> Option<Node> {
   node(
      0,
      Component::Text(Text {
         value: value.to_owned(),
         style,
         color,
      }),
   )
}

fn input(tag: u32, initial: &str, placeholder: &str, style: InputStyle) -> Option<Node> {
   node(
      tag,
      Component::Input(Input {
         initial: initial.to_owned(),
         placeholder: placeholder.to_owned(),
         style,
         multiline: false,
      }),
   )
}

fn add(parent: &Node, child: Option<Node>) {
   if let Some(child) = child {
      parent.insert(&child, None);
   }
}

/// A Discord table group: `title` as its heading, then `rows`.
fn group(title: &str, rows: Vec<Option<Node>>) -> Option<Node> {
   group_with(title, None, rows)
}

/// A group with `description` under its rows.
fn group_with(title: &str, description: Option<&str>, rows: Vec<Option<Node>>) -> Option<Node> {
   let group = design::group(0, (!title.is_empty()).then_some(title), description)
      .inspect_err(|err| write(Level::Warn, &format!("page group: {err:?}")))
      .ok()?;
   for row in rows {
      add(&group, row);
   }
   Some(group)
}

/// A titled group of text boxes, which are not rows: the heading, then the
/// boxes under it.
fn fields(title: &str, inputs: Vec<Option<Node>>) -> Option<Node> {
   let column = column(Space::Sm)?;
   add(&column, group(title, Vec::new()));
   for input in inputs {
      add(&column, input);
   }
   Some(column)
}

/// A radio group for one choice of a filter.
fn choices(
   b: &mut Builder,
   title: &str,
   options: &[(&'static str, &str)],
   current: &str,
   make: fn(&'static str) -> Act,
) -> Option<Node> {
   let rows = options
      .iter()
      .map(|(value, text)| b.radio(text, make(*value), *value == current))
      .collect();
   group(title, rows)
}

/// Puts a page up with `view`, and the search box when `search` is given.
fn mount(title: &str, view: View, search: Option<(&str, &str)>) {
   let Some(root) = node(
      ROOT,
      Component::Column(Stack {
         gap:   Space::Md,
         align: Align::Stretch,
         wrap:  false,
      }),
   ) else {
      return;
   };
   if let Some((initial, placeholder)) = search {
      add(&root, input(SEARCH, initial, placeholder, InputStyle::Search));
   }
   let (Some(scroll), Some(holder)) = (
      node(
         0,
         Component::Scroll(Scroll {
            max_height: None,
            columns:    1,
         }),
      ),
      column(Space::Lg),
   ) else {
      return;
   };
   scroll.insert(&holder, None);
   root.insert(&scroll, None);
   let mounted = match open_page(title, &root) {
      Ok(mounted) => mounted,
      Err(err) => {
         write(Level::Warn, &format!("opening {title}: {err:?}"));
         return;
      },
   };
   OPEN.set(Some(Open {
      _mounted: mounted,
      holder,
      body: None,
      acts: Vec::new(),
      view,
   }));
   redraw();
}

/// Draws the open page's body again.
fn redraw() {
   OPEN.with_borrow_mut(|open| {
      let Some(open) = open.as_mut() else {
         return;
      };
      let mut builder = Builder::default();
      let body = match &open.view {
         View::History(history) => history_body(&mut builder, history),
         View::Diff(id) => diff_body(*id),
         View::Colors { slot, drafts } => colors_body(&mut builder, *slot, drafts),
         View::Ignored => ignored_body(&mut builder),
         View::Servers { all, search } => servers_body(&mut builder, all, search),
      };
      let Some(body) = body else {
         return;
      };
      if let Some(old) = open.body.take() {
         open.holder.remove(&old);
      }
      open.holder.insert(&body, None);
      open.body = Some(body);
      open.acts = builder.acts;
   });
}

/// The journal changed: the open page draws it again soon.
pub fn journal_changed() {
   let open = OPEN.with_borrow(|open| {
      open.as_ref().is_some_and(|open| {
         matches!(open.view, View::History(_) | View::Diff(_) | View::Ignored)
      })
   });
   if open && !QUEUED.replace(true) {
      defer(Hook::Refresh.into(), 0);
   }
}

pub async fn refresh() {
   QUEUED.set(false);
   let history = OPEN.with_borrow(|open| {
      open.as_ref()
         .is_some_and(|open| matches!(open.view, View::History(_)))
   });
   if history {
      let items = crate::journal();
      let (channels, guilds) = names(&items).await;
      OPEN.with_borrow_mut(|open| {
         if let Some(Open {
            view: View::History(history),
            ..
         }) = open.as_mut()
         {
            history.items = items;
            history.channels = channels;
            history.guilds = guilds;
         }
      });
   }
   redraw();
}

/// Channel and server names for `items`, from Phoenix's cache.
async fn names(items: &[Item]) -> (HashMap<u64, String>, HashMap<u64, String>) {
   let guilds = crate::servers().await.into_iter().collect::<HashMap<_, _>>();
   let mut channels = HashMap::new();
   for item in items {
      let Some(channel) = item.channel else {
         continue;
      };
      if channels.contains_key(&channel) || channels.len() >= 150 {
         continue;
      }
      if let Some(name) = crate::channel_name(channel, false).await {
         channels.insert(channel, name);
      }
   }
   (channels, guilds)
}

pub async fn open_history(edited: Option<bool>) {
   let items = crate::journal();
   let (channels, guilds) = names(&items).await;
   let (title, kind) = match edited {
      Some(true) => ("Edited messages", "edited"),
      Some(false) => ("Deleted messages", "deleted"),
      None => ("History", ""),
   };
   let history = History {
      filter: HistoryFilter {
         kind: kind.to_owned(),
         ..HistoryFilter::default()
      },
      items,
      shown: PAGE_SIZE,
      expanded: false,
      save: String::new(),
      channels,
      guilds,
   };
   mount(
      title,
      View::History(Box::new(history)),
      Some(("", "Words, \"phrase\", -word, from:name, has:link…")),
   );
}

pub fn open_diff(id: u64) {
   if crate::versions(id).len() < 2 {
      toast("This message has no earlier version");
      return;
   }
   mount("Compare edits", View::Diff(id), None);
}

pub fn open_colors() {
   let colors = crate::colors();
   let drafts = ColorSlot::ALL.map(|slot| colors.get(slot));
   mount("Colors", View::Colors { slot: None, drafts }, None);
}

pub fn open_ignored() {
   mount("Ignored users, DMs and channels", View::Ignored, None);
}

pub async fn open_servers() {
   let all = crate::servers().await;
   mount(
      "Choose servers to log",
      View::Servers {
         all,
         search: String::new(),
      },
      Some(("", "Search servers")),
   );
}

fn saved() -> Vec<SavedFilter> {
   storage::get("savedFilters")
      .and_then(|text| Vec::<SavedFilter>::parse(&text))
      .unwrap_or_default()
}

fn store_saved(list: &[SavedFilter]) {
   if let Err(err) = storage::set("savedFilters", &list.to_json()) {
      write(Level::Warn, &format!("saving searches: {err}"));
   }
}

/// How many filters differ from the defaults, the search box aside.
fn active_filters(filter: &HistoryFilter) -> usize {
   [
      !filter.author.trim().is_empty(),
      !filter.channel.trim().is_empty(),
      !filter.server.trim().is_empty(),
      !filter.place.is_empty(),
      !filter.sender.is_empty(),
      !filter.range.is_empty(),
      !filter.sort.is_empty(),
      filter.case_sensitive,
      filter.whole_word,
      filter.regex,
   ]
   .into_iter()
   .filter(|on| *on)
   .count()
      + filter.has.len()
}

/// A short summary of a saved search, like Valenced's.
fn summary(filter: &HistoryFilter) -> String {
   let mut parts = Vec::new();
   if !filter.query.is_empty() {
      parts.push(format!("\"{}\"", filter.query));
   }
   if !filter.kind.is_empty() {
      parts.push(filter.kind.clone());
   }
   let count = active_filters(filter);
   if count > 0 {
      parts.push(format!("{count} filters"));
   }
   if parts.is_empty() {
      "Tap to apply".to_owned()
   } else {
      parts.join(" · ")
   }
}

fn date_error(filter: &HistoryFilter) -> Option<&'static str> {
   if filter.range != "custom" {
      return None;
   }
   let from = (!filter.from.trim().is_empty()).then(|| time::parse_date(&filter.from));
   let to = (!filter.to.trim().is_empty()).then(|| time::parse_date(&filter.to));
   if matches!(from, Some(None)) || matches!(to, Some(None)) {
      return Some("Enter a date as YYYY-MM-DD.");
   }
   if let (Some(Some(from)), Some(Some(to))) = (from, to)
      && to < from
   {
      return Some("Use a date on or after the start date.");
   }
   None
}

/// A comma list of names or ids: whether `name` or `id` passes it.
fn listed(list: &str, name: &str, id: Option<u64>) -> bool {
   let mut wanted = false;
   let mut found = false;
   for term in list.split(',').map(str::trim).filter(|term| !term.is_empty()) {
      let (exclude, term) = match term.strip_prefix(['!', '-']) {
         Some(rest) => (true, rest.trim()),
         None => (false, term),
      };
      let hit = if term.len() >= 15 && term.chars().all(|c| c.is_ascii_digit()) {
         id.is_some_and(|id| id.to_string() == term)
      } else {
         name.to_lowercase().contains(&term.to_lowercase())
      };
      if exclude {
         if hit {
            return false;
         }
      } else {
         wanted = true;
         found |= hit;
      }
   }
   !wanted || found
}

/// One search word, field or phrase.
enum Term {
   Text(String),
   Field(String, String),
}

/// Words joined by OR, maybe negated.
struct Clause {
   negate: bool,
   alts:   Vec<Term>,
}

fn words(query: &str) -> Vec<String> {
   let mut out = Vec::new();
   let mut current = String::new();
   let mut quoted = false;
   for c in query.chars() {
      match c {
         '"' => {
            quoted = !quoted;
            current.push(c);
         },
         c if c.is_whitespace() && !quoted => {
            if !current.is_empty() {
               out.push(std::mem::take(&mut current));
            }
         },
         c => current.push(c),
      }
   }
   if !current.is_empty() {
      out.push(current);
   }
   out
}

fn clauses(query: &str) -> Vec<Clause> {
   let mut out: Vec<Clause> = Vec::new();
   let mut join = false;
   for word in words(query) {
      if word == "OR" || word == "|" {
         join = !out.is_empty();
         continue;
      }
      let (negate, word) = match word.strip_prefix('-') {
         Some(rest) if !rest.is_empty() => (true, rest.to_owned()),
         _ => (false, word),
      };
      let term = match word.split_once(':') {
         Some((field, value))
            if !value.is_empty()
               && matches!(
                  field.to_lowercase().as_str(),
                  "from" | "in" | "server" | "is" | "has" | "before" | "after" | "during"
               ) =>
         {
            Term::Field(field.to_lowercase(), value.trim_matches('"').to_owned())
         },
         _ => Term::Text(word.trim_matches('"').to_owned()),
      };
      match out.last_mut() {
         Some(last) if join && !negate => last.alts.push(term),
         _ => out.push(Clause {
            negate,
            alts: vec![term],
         }),
      }
      join = false;
   }
   out
}

/// Whether `text` holds `term`, as the search options say.
fn holds(text: &str, term: &str, filter: &HistoryFilter) -> bool {
   if term.is_empty() {
      return true;
   }
   let (text, term) = if filter.case_sensitive {
      (text.to_owned(), term.to_owned())
   } else {
      (text.to_lowercase(), term.to_lowercase())
   };
   if !filter.whole_word {
      return text.contains(&term);
   }
   text.match_indices(&term).any(|(at, found)| {
      let before = text[..at].chars().next_back();
      let after = text[at + found.len()..].chars().next();
      !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
   })
}

struct Context<'a> {
   filter:   &'a HistoryFilter,
   channels: &'a HashMap<u64, String>,
   guilds:   &'a HashMap<u64, String>,
   pattern:  Option<Pattern>,
   now:      u64,
}

impl Context<'_> {
   fn channel(&self, item: &Item) -> String {
      match item.channel {
         Some(channel) => self.channels.get(&channel).cloned().unwrap_or_else(|| {
            if item.guild.is_none() {
               "Direct message".to_owned()
            } else {
               channel.to_string()
            }
         }),
         None => String::new(),
      }
   }

   fn server(&self, item: &Item) -> String {
      item
         .guild
         .map(|guild| self.guilds.get(&guild).cloned().unwrap_or_else(|| guild.to_string()))
         .unwrap_or_default()
   }

   fn has(&self, item: &Item, what: &str) -> bool {
      let text = !item.before.trim().is_empty()
         || item.after.as_deref().is_some_and(|after| !after.trim().is_empty());
      match what {
         "text" => text,
         "notext" => !text,
         "link" | "links" | "url" => item.link,
         "media" | "image" | "file" | "attachment" | "video" => item.media,
         "embed" => item.embed,
         "sticker" => item.sticker,
         "ping" | "mention" => item.ping,
         "everyone" => item.everyone,
         "reply" => item.reply,
         "textChanged" => {
            !item.deleted
               && !item.files_removed
               && item.after.as_deref().is_some_and(|after| after != item.before)
         },
         _ => false,
      }
   }

   fn term(&self, item: &Item, term: &Term) -> bool {
      match term {
         Term::Text(text) => {
            let channel = self.channel(item);
            let server = self.server(item);
            let id = item.id.to_string();
            [
               item.before.as_str(),
               item.after.as_deref().unwrap_or_default(),
               item.name.as_str(),
               channel.as_str(),
               server.as_str(),
               id.as_str(),
            ]
            .iter()
            .any(|field| holds(field, text, self.filter))
         },
         Term::Field(field, value) => {
            let value_lower = value.to_lowercase();
            match field.as_str() {
               "from" => listed(value, &item.name, item.author),
               "in" => listed(value, &self.channel(item), item.channel),
               "server" => listed(value, &self.server(item), item.guild),
               "is" => match value_lower.as_str() {
                  "edited" => !item.deleted,
                  "deleted" => item.deleted,
                  "dm" => item.guild.is_none(),
                  "server" => item.guild.is_some(),
                  "bot" => item.bot,
                  "me" | "mine" => item.mine,
                  "reply" => item.reply,
                  "ping" | "mention" => item.ping,
                  "everyone" => item.everyone,
                  _ => false,
               },
               "has" => self.has(item, &value_lower),
               "before" => time::parse_date(value).is_some_and(|day| item.at < day),
               "after" => time::parse_date(value).is_some_and(|day| item.at >= day + DAY),
               "during" => {
                  time::parse_date(value).is_some_and(|day| item.at >= day && item.at < day + DAY)
               },
               _ => false,
            }
         },
      }
   }

   fn matches(&self, item: &Item) -> bool {
      let filter = self.filter;
      match filter.kind.as_str() {
         "edited" if item.deleted => return false,
         "deleted" if !item.deleted => return false,
         _ => {},
      }
      let since = match filter.range.as_str() {
         "hour" => self.now.saturating_sub(3_600_000),
         "today" => time::midnight(self.now),
         "day" => self.now.saturating_sub(DAY),
         "week" => self.now.saturating_sub(7 * DAY),
         "month" => self.now.saturating_sub(30 * DAY),
         "custom" => time::parse_date(&filter.from).unwrap_or(0),
         _ => 0,
      };
      if item.at < since {
         return false;
      }
      if filter.range == "custom"
         && let Some(to) = time::parse_date(&filter.to)
         && item.at >= to + DAY
      {
         return false;
      }
      match filter.place.as_str() {
         "servers" if item.guild.is_none() => return false,
         "dms" if item.guild.is_some() => return false,
         _ => {},
      }
      let sender = match filter.sender.as_str() {
         "people" => !item.bot,
         "bots" => item.bot,
         "me" => item.mine,
         "others" => !item.mine,
         _ => true,
      };
      if !sender || !filter.has.iter().all(|what| self.has(item, what)) {
         return false;
      }
      if !listed(&filter.author, &item.name, item.author)
         || !listed(&filter.channel, &self.channel(item), item.channel)
         || !listed(&filter.server, &self.server(item), item.guild)
      {
         return false;
      }
      if let Some(pattern) = &self.pattern {
         let found = |text: &str| !pattern.find(text).is_empty();
         return found(&item.before) || item.after.as_deref().is_some_and(found);
      }
      clauses(&filter.query).iter().all(|clause| {
         clause.alts.iter().any(|term| self.term(item, term)) != clause.negate
      })
   }
}

fn pattern(filter: &HistoryFilter) -> Result<Option<Pattern>, ()> {
   if !filter.regex || filter.query.is_empty() {
      return Ok(None);
   }
   let flags = if filter.case_sensitive {
      PatternFlags::UNICODE
   } else {
      PatternFlags::IGNORE_CASE | PatternFlags::UNICODE
   };
   Pattern::parse(&filter.query, flags).map(Some).map_err(|_| ())
}

fn top(counts: impl Iterator<Item = (String, Act)>) -> Vec<(String, usize, Act)> {
   let mut seen: Vec<(String, usize, Act)> = Vec::new();
   for (name, act) in counts {
      match seen.iter_mut().find(|(known, ..)| *known == name) {
         Some(found) => found.1 += 1,
         None => seen.push((name, 1, act)),
      }
   }
   seen.sort_by(|a, b| b.1.cmp(&a.1));
   seen.truncate(3);
   seen
}

/// Valenced's filter groups, shown under Filters and saved searches.
fn filter_groups(b: &mut Builder, body: &Node, history: &History) {
   let filter = &history.filter;
   add(
      body,
      choices(
         b,
         "Event",
         &[("", "Edited and deleted"), ("edited", "Edited"), ("deleted", "Deleted")],
         &filter.kind,
         Act::Kind,
      ),
   );
   let when = choices(
      b,
      "When",
      &[
         ("", "Any time"),
         ("hour", "Last hour"),
         ("today", "Today"),
         ("day", "Last 24 hours"),
         ("week", "Last 7 days"),
         ("month", "Last 30 days"),
         ("custom", "Between dates"),
      ],
      &filter.range,
      Act::Range,
   );
   add(body, when);
   if filter.range == "custom" {
      add(
         body,
         fields("Between dates", vec![
            b.input(Act::Field(Field::From), &filter.from, "From date (YYYY-MM-DD)"),
            b.input(Act::Field(Field::To), &filter.to, "To date (YYYY-MM-DD)"),
         ]),
      );
      if let Some(error) = date_error(filter) {
         add(body, colored(error, TextStyle::Muted, Some(RED)));
      }
   }
   add(
      body,
      choices(
         b,
         "Where",
         &[("", "Everywhere"), ("servers", "Servers only"), ("dms", "Direct messages and groups")],
         &filter.place,
         Act::Place,
      ),
   );
   add(
      body,
      choices(
         b,
         "Sent by",
         &[
            ("", "Anyone"),
            ("people", "People only (no bots)"),
            ("bots", "Bots only"),
            ("me", "Only my messages"),
            ("others", "Everyone but me"),
         ],
         &filter.sender,
         Act::Sender,
      ),
   );
   let mut must = vec![
      ("text", "Has text"),
      ("notext", "No text (only media or embeds)"),
      ("link", "Has a link"),
      ("media", "Has a photo, video or file"),
      ("embed", "Has an embed"),
      ("sticker", "Has a sticker"),
      ("ping", "Pings me"),
      ("everyone", "Pings @everyone or @here"),
      ("reply", "Is a reply"),
   ];
   if filter.kind != "deleted" {
      must.push(("textChanged", "Text changed in the edit"));
   }
   let toggles = must
      .into_iter()
      .map(|(what, text)| b.checkbox(text, Act::Has(what), filter.has.iter().any(|has| has == what)))
      .collect();
   add(body, group("The message must", toggles));
   let inputs = vec![
      b.input(Act::Field(Field::Author), &filter.author, "Authors: names or IDs, !name leaves one out"),
      b.input(Act::Field(Field::Channel), &filter.channel, "Channels: names or IDs"),
      b.input(Act::Field(Field::Server), &filter.server, "Servers: names or IDs"),
   ];
   add(body, fields("Authors, channels and servers", inputs));
   let search_options = vec![
      b.toggle("Match case", Act::Case, filter.case_sensitive),
      b.toggle("Whole words only", Act::Word, filter.whole_word && !filter.regex),
      b.toggle("Regular expression\nTested on the text before and after", Act::Regex, filter.regex),
   ];
   add(
      body,
      group_with(
         "Search options",
         Some(
            "Search tips: all words must match, \"phrase\" matches exactly, -word leaves one \
             out, a OR b matches either. from:, in:, server:, is:edited, is:deleted, is:dm, \
             is:bot, is:me, has:link, has:media, has:embed, has:sticker, before:, after: and \
             during: (YYYY-MM-DD).",
         ),
         search_options,
      ),
   );
   add(
      body,
      choices(
         b,
         "Order",
         &[
            ("", "Newest first"),
            ("oldest", "Oldest first"),
            ("author", "By author"),
            ("channel", "By channel"),
            ("longest", "Longest text first"),
         ],
         &filter.sort,
         Act::Sort,
      ),
   );
   add(
      body,
      fields("Save this search", vec![
         b.input(Act::Field(Field::SaveName), &history.save, "Name"),
         b.button("Save search", Act::Save, ButtonVariant::Primary),
      ]),
   );
   let list = saved();
   let mut rows = list
      .iter()
      .enumerate()
      .map(|(index, saved)| b.link(&format!("{}\n{}", saved.name, summary(&saved.filter)), Act::Saved(index)))
      .collect::<Vec<_>>();
   if rows.is_empty() {
      rows.push(note("No saved searches yet"));
   }
   add(body, group("Saved searches", rows));
}

fn history_body(b: &mut Builder, history: &History) -> Option<Node> {
   let body = column(Space::Lg)?;
   let filter = &history.filter;
   let options = crate::opts();
   let regex = pattern(filter);
   let bad_regex = regex.is_err();
   let context = Context {
      filter,
      channels: &history.channels,
      guilds: &history.guilds,
      pattern: regex.ok().flatten(),
      now: now(),
   };
   if bad_regex {
      add(&body, colored("Not a valid regular expression.", TextStyle::Muted, Some(RED)));
   }
   let count = active_filters(filter);
   let toggle = if history.expanded {
      "Hide filters".to_owned()
   } else {
      "Filters and saved searches".to_owned()
   };
   let toggle = if count > 0 {
      format!("{toggle}\n{count} filters on")
   } else {
      toggle
   };
   let mut top_rows = vec![b.link(&toggle, Act::Filters)];
   if count > 0 || !filter.query.is_empty() {
      top_rows.push(b.action("Clear search and filters", Act::Clear));
   }
   add(&body, group("", top_rows));
   if history.expanded {
      filter_groups(b, &body, history);
   }

   let mut matched = history
      .items
      .iter()
      .filter(|item| !bad_regex && context.matches(item))
      .collect::<Vec<_>>();
   match filter.sort.as_str() {
      "oldest" => matched.sort_by_key(|item| item.at),
      "author" => matched.sort_by_key(|item| item.name.to_lowercase()),
      "channel" => matched.sort_by_key(|item| context.channel(item).to_lowercase()),
      "longest" => matched.sort_by_key(|item| std::cmp::Reverse(item.before.chars().count())),
      _ => {},
   }

   if matched.len() > 1 {
      let authors = top(matched.iter().map(|item| (item.name.clone(), Act::ByAuthor(item.name.clone()))));
      let places = top(matched.iter().map(|item| {
         if item.guild.is_none() {
            ("Direct messages".to_owned(), Act::ByChannel(None))
         } else {
            (format!("#{}", context.channel(item)), Act::ByChannel(item.channel))
         }
      }));
      let rows = authors
         .into_iter()
         .chain(places)
         .map(|(name, count, act)| {
            let noun = if count == 1 { "entry" } else { "entries" };
            b.action(&format!("{name}\n{count} {noun}"), act)
         })
         .collect();
      add(&body, group("In these results", rows));
   }

   let edited = history.items.iter().filter(|item| !item.deleted).count();
   let deleted = history.items.len() - edited;
   let mut rows = Vec::new();
   if matched.is_empty() {
      if history.items.is_empty() {
         rows.push(note("Nothing logged yet"));
      } else {
         rows.push(note("No matching entries\nTry fewer filters, or clear them."));
      }
   }
   for item in matched.iter().take(history.shown) {
      let kind = if item.deleted { "Deleted" } else { "Edited" };
      let place = if item.guild.is_none() {
         "Direct message".to_owned()
      } else {
         format!("#{} · {}", context.channel(item), context.server(item))
      };
      let text = crate::shorten(&item.before.replace('\n', " "), 160);
      rows.push(b.link(
         &format!(
            "@{} · {kind}\n{} {} · {place} · {text}",
            item.name,
            time::date(item.at),
            options.clock(item.at)
         ),
         Act::Details(item.id, item.at),
      ));
   }
   if matched.len() > history.shown {
      rows.push(b.action(
         &format!("Show more ({} left)", matched.len() - history.shown),
         Act::More,
      ));
   }
   add(
      &body,
      group(
         &format!(
            "History · {} of {} · {edited} edited · {deleted} deleted",
            matched.len(),
            history.items.len()
         ),
         rows,
      ),
   );
   Some(body)
}

fn diff_body(id: u64) -> Option<Node> {
   let versions = crate::versions(id);
   let body = column(Space::Lg)?;
   add(
      &body,
      label("Removed text is red, added text is green.", TextStyle::Muted),
   );
   for (index, pair) in versions.windows(2).enumerate() {
      let version = column(Space::Sm)?;
      add(
         &version,
         label(&format!("Version {} → {}", index + 1, index + 2), TextStyle::Heading),
      );
      let line = node(
         0,
         Component::Row(Stack {
            gap:   Space::None,
            align: Align::Start,
            wrap:  true,
         }),
      )?;
      for part in diff(&pair[0], &pair[1]) {
         let (text, color) = match &part {
            Part::Same(text) => (text, None),
            Part::Removed(text) => (text, Some(RED)),
            Part::Added(text) => (text, Some(GREEN)),
         };
         add(&line, colored(text, TextStyle::Body, color));
      }
      add(&version, Some(line));
      add(&body, Some(version));
   }
   Some(body)
}

fn colors_body(b: &mut Builder, slot: Option<ColorSlot>, drafts: &[String; 5]) -> Option<Node> {
   let body = column(Space::Lg)?;
   let colors = crate::colors();
   let Some(slot) = slot else {
      let rows = ColorSlot::ALL
         .into_iter()
         .map(|slot| b.value(slot.title(), Act::Slot(Some(slot)), &colors.get(slot)))
         .collect();
      add(&body, group("Colors", rows));
      return Some(body);
   };
   let current = colors.get(slot);
   let mut rows = vec![b.radio(
      &format!("Default\n{}", slot.fallback()),
      Act::Preset(slot, slot.fallback()),
      current == slot.fallback(),
   )];
   for (name, value) in PRESETS {
      rows.push(b.radio(
         &format!("{name}\n{value}"),
         Act::Preset(slot, value),
         current == value && value != slot.fallback(),
      ));
   }
   add(&body, group(slot.title(), rows));
   let index = ColorSlot::ALL.iter().position(|known| *known == slot).unwrap_or(0);
   add(
      &body,
      fields("Custom color (HEX)", vec![
         b.input(Act::Hex(slot), &drafts[index], "#RRGGBB"),
         b.button("Use this color", Act::UseHex(slot), ButtonVariant::Primary),
      ]),
   );
   add(&body, group("", vec![b.action("Back to colors", Act::Slot(None))]));
   Some(body)
}

fn ignored_body(b: &mut Builder) -> Option<Node> {
   let body = column(Space::Lg)?;
   add(
      &body,
      group_with(
         "Logger exclusions",
         Some(
            "Ignored users are skipped in every chat. Ignored DMs, channels and servers are \
             skipped as a whole. Tap an item to stop ignoring it.",
         ),
         Vec::new(),
      ),
   );
   add(
      &body,
      group("Ignore here", vec![
         b.action("Ignore the open chat", Act::IgnoreHere(false)),
         b.action("Ignore its server", Act::IgnoreHere(true)),
      ]),
   );
   let targets = IGNORED.with_borrow(Clone::clone);
   let users = targets.iter().filter(|target| target.scope == "user").count();
   for (scope, title) in [
      ("user", format!("Ignored users · {users}")),
      ("DM", "Ignored DMs".to_owned()),
      ("channel", "Ignored channels".to_owned()),
      ("server", "Ignored servers".to_owned()),
   ] {
      let mut rows = targets
         .iter()
         .filter(|target| target.scope == scope)
         .map(|target| {
            b.action(
               &format!("{}\n{} · tap to stop ignoring", target.name, target.id),
               Act::Unignore(target.id),
            )
         })
         .collect::<Vec<_>>();
      if rows.is_empty() {
         rows.push(note("None ignored"));
      }
      add(&body, group(&title, rows));
   }
   let options = crate::opts();
   let other = [
      ("Users", options.ignore_users),
      ("Channels", options.ignore_channels),
      ("Servers", options.ignore_guilds),
   ]
   .into_iter()
   .filter(|(_, ids)| !ids.trim().is_empty())
   .map(|(kind, ids)| note(&format!("{kind}\n{ids}")))
   .collect::<Vec<_>>();
   if !other.is_empty() {
      add(&body, group("Other ignored IDs", other));
   }
   Some(body)
}

fn servers_body(b: &mut Builder, all: &[(u64, String)], search: &str) -> Option<Node> {
   let body = column(Space::Lg)?;
   let search = search.trim().to_lowercase();
   let shown = all
      .iter()
      .filter(|(_, name)| search.is_empty() || name.to_lowercase().contains(&search))
      .collect::<Vec<_>>();
   let picked = SERVERS.with_borrow(Clone::clone);
   let clear = if search.is_empty() {
      "Clear"
   } else {
      "Clear shown"
   };
   add(
      &body,
      group("", vec![
         b.action("Select all", Act::SelectAll),
         b.action(clear, Act::ClearShown),
      ]),
   );
   let logged = all.iter().filter(|(id, _)| picked.contains(id)).count();
   let mut rows = shown
      .iter()
      .map(|(id, name)| b.toggle(name, Act::Server(*id), picked.contains(id)))
      .collect::<Vec<_>>();
   if rows.is_empty() {
      rows.push(note(if all.is_empty() {
         "No servers found"
      } else {
         "No server matches"
      }));
   }
   add(
      &body,
      group(&format!("Servers · {logged} of {} logged", all.len()), rows),
   );
   Some(body)
}

/// Changes the open History and draws it again.
fn with_history(change: impl FnOnce(&mut History)) {
   OPEN.with_borrow_mut(|open| {
      if let Some(Open {
         view: View::History(history),
         ..
      }) = open.as_mut()
      {
         change(&mut **history);
      }
   });
   redraw();
}

fn flip_has(history: &mut History, what: &'static str, on: bool) {
   history.filter.has.retain(|has| has != what);
   if on {
      history.filter.has.push(what.to_owned());
      // Has text and No text leave each other out.
      let other = match what {
         "text" => Some("notext"),
         "notext" => Some("text"),
         _ => None,
      };
      if let Some(other) = other {
         history.filter.has.retain(|has| has != other);
      }
   }
}

fn save_search() {
   let Some((name, filter)) = OPEN.with_borrow(|open| match open.as_ref().map(|open| &open.view) {
      Some(View::History(history)) => Some((history.save.trim().to_owned(), history.filter.clone())),
      _ => None,
   }) else {
      return;
   };
   if name.is_empty() {
      toast("Name the search first");
      return;
   }
   if filter.query.is_empty() && active_filters(&filter) == 0 && filter.kind.is_empty() {
      toast("Set a search or a filter first");
      return;
   }
   if date_error(&filter).is_some() || pattern(&filter).is_err() {
      toast("Fix the search first");
      return;
   }
   let name = name.chars().take(48).collect::<String>();
   let mut list = saved();
   list.retain(|saved| !saved.name.eq_ignore_ascii_case(&name));
   list.insert(0, SavedFilter { name, filter });
   list.truncate(SAVED_LIMIT);
   store_saved(&list);
   with_history(|history| history.save.clear());
   toast("Search saved");
}

/// Apply or remove saved search `index`, as the user picks.
async fn saved_search(index: usize) {
   let Some(search) = saved().into_iter().nth(index) else {
      return;
   };
   let picked = choose(Some(search.name.clone()), Some(summary(&search.filter)), vec![
      Choice {
         label:  "Apply".to_owned(),
         icon:   None,
         danger: false,
      },
      Choice {
         label:  "Remove".to_owned(),
         icon:   None,
         danger: true,
      },
      Choice {
         label:  "Cancel".to_owned(),
         icon:   None,
         danger: false,
      },
   ])
   .await;
   match picked {
      Some(0) => with_history(|history| {
         history.filter = search.filter;
         history.shown = PAGE_SIZE;
         history.expanded = false;
      }),
      Some(1) => {
         let mut list = saved();
         list.retain(|kept| kept.name != search.name);
         store_saved(&list);
         redraw();
      },
      _ => {},
   }
}

async fn ignore_here(server: bool) {
   let place = current_place();
   let target = if server {
      let Some(guild) = place.guild else {
         toast("Open a server channel first");
         return;
      };
      let name = crate::servers()
         .await
         .into_iter()
         .find(|(id, _)| *id == guild)
         .map_or_else(|| guild.to_string(), |(_, name)| name);
      Target {
         id: guild,
         scope: "server".to_owned(),
         name,
      }
   } else {
      let Some(channel) = place.channel else {
         toast("Open a chat first");
         return;
      };
      let name = crate::channel_name(channel, false)
         .await
         .unwrap_or_else(|| channel.to_string());
      Target {
         id: channel,
         scope: if place.guild.is_none() { "DM" } else { "channel" }.to_owned(),
         name,
      }
   };
   toast(&format!("Ignoring {} in logger", target.name));
   crate::ignore(target);
   redraw();
}

/// Adds or takes away every server the search shows.
fn select_shown(select: bool) {
   let shown = OPEN.with_borrow(|open| match open.as_ref().map(|open| &open.view) {
      Some(View::Servers { all, search }) => {
         let search = search.trim().to_lowercase();
         all.iter()
            .filter(|(_, name)| search.is_empty() || name.to_lowercase().contains(&search))
            .map(|(id, _)| *id)
            .collect::<Vec<_>>()
      },
      _ => Vec::new(),
   });
   SERVERS.with_borrow_mut(|servers| {
      for id in shown {
         if select {
            servers.insert(id);
         } else {
            servers.remove(&id);
         }
      }
   });
   crate::save_servers();
   redraw();
}

fn use_hex(slot: ColorSlot) {
   let draft = OPEN.with_borrow(|open| match open.as_ref().map(|open| &open.view) {
      Some(View::Colors { drafts, .. }) => ColorSlot::ALL
         .iter()
         .position(|known| *known == slot)
         .map(|index| drafts[index].trim().to_owned()),
      _ => None,
   });
   let Some(draft) = draft else {
      return;
   };
   let draft = if draft.starts_with('#') {
      draft
   } else {
      format!("#{draft}")
   };
   if crate::hex(&draft).is_none() {
      toast("Enter a color as #RRGGBB");
      return;
   }
   crate::COLORS.with_borrow_mut(|colors| colors.set(slot, draft.to_ascii_uppercase()));
   crate::save_colors();
   redraw();
}

async fn act(act: Act, toggled: Option<bool>) {
   match act {
      Act::Kind(value) => with_history(|history| history.filter.kind = value.to_owned()),
      Act::Range(value) => with_history(|history| history.filter.range = value.to_owned()),
      Act::Place(value) => with_history(|history| history.filter.place = value.to_owned()),
      Act::Sender(value) => with_history(|history| history.filter.sender = value.to_owned()),
      Act::Sort(value) => with_history(|history| history.filter.sort = value.to_owned()),
      Act::Has(what) => with_history(|history| {
         let on = toggled.unwrap_or_else(|| !history.filter.has.iter().any(|has| has == what));
         flip_has(history, what, on);
      }),
      Act::Case => with_history(|history| {
         history.filter.case_sensitive = toggled.unwrap_or(!history.filter.case_sensitive);
      }),
      Act::Word => with_history(|history| {
         history.filter.whole_word = toggled.unwrap_or(!history.filter.whole_word);
      }),
      Act::Regex => with_history(|history| {
         history.filter.regex = toggled.unwrap_or(!history.filter.regex);
      }),
      Act::Filters => with_history(|history| history.expanded = !history.expanded),
      Act::Clear => with_history(|history| {
         let kind = std::mem::take(&mut history.filter.kind);
         history.filter = HistoryFilter {
            kind,
            ..HistoryFilter::default()
         };
         history.shown = PAGE_SIZE;
      }),
      Act::Save => save_search(),
      Act::Saved(index) => saved_search(index).await,
      Act::ByAuthor(name) => with_history(|history| history.filter.author = name),
      Act::ByChannel(channel) => with_history(|history| match channel {
         Some(channel) => history.filter.channel = channel.to_string(),
         None => history.filter.place = "dms".to_owned(),
      }),
      Act::Details(id, at) => crate::show_details(id, Some(at)).await,
      Act::More => with_history(|history| history.shown += PAGE_SIZE),
      Act::Slot(picked) => {
         OPEN.with_borrow_mut(|open| {
            if let Some(Open {
               view: View::Colors { slot, .. },
               ..
            }) = open.as_mut()
            {
               *slot = picked;
            }
         });
         redraw();
      },
      Act::Preset(slot, value) => {
         crate::COLORS.with_borrow_mut(|colors| colors.set(slot, value.to_owned()));
         crate::save_colors();
         redraw();
      },
      Act::UseHex(slot) => use_hex(slot),
      Act::Unignore(id) => {
         crate::unignore(id);
         redraw();
      },
      Act::IgnoreHere(server) => ignore_here(server).await,
      Act::Server(id) => {
         SERVERS.with_borrow_mut(|servers| {
            let on = toggled.unwrap_or(!servers.contains(&id));
            if on {
               servers.insert(id);
            } else {
               servers.remove(&id);
            }
         });
         crate::save_servers();
         redraw();
      },
      Act::SelectAll => select_shown(true),
      Act::ClearShown => select_shown(false),
      Act::Field(_) | Act::Hex(_) => {},
   }
}

/// Text typed in a field of the body, kept without a redraw so it keeps focus.
fn typed(act: &Act, text: String) {
   OPEN.with_borrow_mut(|open| {
      let Some(open) = open.as_mut() else {
         return;
      };
      match (act, &mut open.view) {
         (Act::Field(field), View::History(history)) => match field {
            Field::Author => history.filter.author = text,
            Field::Channel => history.filter.channel = text,
            Field::Server => history.filter.server = text,
            Field::From => history.filter.from = text,
            Field::To => history.filter.to = text,
            Field::SaveName => history.save = text,
         },
         (Act::Hex(slot), View::Colors { drafts, .. }) => {
            if let Some(index) = ColorSlot::ALL.iter().position(|known| known == slot) {
               drafts[index] = text;
            }
         },
         _ => {},
      }
   });
}

pub async fn event(tag: u32, event: Event) {
   if tag == ROOT {
      if matches!(event, Event::Dismissed) {
         OPEN.set(None);
      }
      return;
   }
   if tag == SEARCH {
      let (Event::Input(text) | Event::Submit(text)) = event else {
         return;
      };
      OPEN.with_borrow_mut(|open| match open.as_mut().map(|open| &mut open.view) {
         Some(View::History(history)) => {
            history.filter.query = text.chars().take(300).collect();
            history.shown = PAGE_SIZE;
         },
         Some(View::Servers { search, .. }) => *search = text,
         _ => {},
      });
      redraw();
      return;
   }
   let Some(index) = tag.checked_sub(BASE) else {
      return;
   };
   let Some(found) = OPEN.with_borrow(|open| {
      open.as_ref()?
         .acts
         .get(usize::try_from(index).ok()?)
         .cloned()
   }) else {
      return;
   };
   match event {
      Event::Press => act(found, None).await,
      Event::Toggled(on) => act(found, Some(on)).await,
      Event::Input(text) => typed(&found, text),
      Event::Submit(text) => {
         typed(&found, text);
         match found {
            // A typed filter applies once it is submitted.
            Act::Field(Field::SaveName) => save_search(),
            Act::Field(_) => with_history(|history| history.shown = PAGE_SIZE),
            Act::Hex(slot) => use_hex(slot),
            _ => {},
         }
      },
      _ => {},
   }
}
