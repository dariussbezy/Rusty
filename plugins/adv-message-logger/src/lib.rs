//! Adv. Message Logger: Valenced's AML for Rusty. Keeps a local journal of
//! edited and deleted messages, keeps them visible in chat and compares edits.
//!
//! Built on Sunbird's `message-logger` (EUPL-1.2, by amaanq): the capture,
//! restore and save logic below comes from it, extended to match the Valenced
//! plugin feature for feature where Phoenix allows it.

/// Edit word diffs for Compare edits.
mod diff;
/// Plain text for hosts that cannot draw Discord markup themselves.
mod markup;
/// The History, Compare edits, Colors, Ignored and Servers pages.
mod pages;
/// Local times and dates.
mod time;

use std::{
   cell::{
      Cell as Flag,
      RefCell,
   },
   collections::{
      HashMap,
      HashSet,
   },
};

use sunbird::plugin::{
   discord::{
      Endpoint,
      Method,
      Pattern,
      Request as DiscordRequest,
      Response,
      Route,
   },
   discord_write::{
      intercept_requests,
      intercept_responses,
   },
   entities::{
      Body,
      Message,
      MessageFlags,
   },
   gateway::{
      Filter,
      Payload,
      Subscription,
      subscribe,
   },
   host::{
      current_user,
      defer,
      now,
      running_on,
      sleep,
   },
   json::Value,
   log::{
      Level,
      write,
   },
   rewrite::{
      enqueue,
      intercept,
      set_raw_json,
   },
   settings::{
      Choice as SettingChoice,
      Group,
      Kind,
      Select,
      Spec,
      SwitchSpec,
   },
   storage,
   stores::{
      Cell,
      sql,
   },
   types::{
      Icon,
      Platform,
      Snowflake,
   },
   ui::{
      Action,
      Choice,
      Decorator,
      MessageAction,
      Piece,
      Rendered,
      add_message_action,
      choose,
      current_place,
      decorate,
      open_url,
      toast,
   },
};
use sunbird_sdk::{
   Api,
   Decoration,
   Event,
};
use time::DAY;

#[derive(Clone, Copy, PartialEq, Eq, sunbird_sdk::Choice)]
enum CaptureMode {
   #[choice(value = "all", label = "All")]
   All,
   #[choice(value = "loaded", label = "Loaded")]
   Loaded,
}

#[derive(Clone, Copy, PartialEq, Eq, sunbird_sdk::Choice)]
enum MessageStyle {
   #[choice(value = "highlight", label = "Highlight")]
   Highlight,
   #[choice(value = "box", label = "Box")]
   Boxed,
   #[choice(value = "text", label = "Text only")]
   Text,
}

#[derive(Clone, Copy, PartialEq, Eq, sunbird_sdk::Choice)]
enum QuoteAuthorAs {
   #[choice(value = "mention", label = "@mention")]
   Mention,
   #[choice(value = "name", label = "@name")]
   Name,
}

#[derive(Clone, Copy, PartialEq, Eq, sunbird_sdk::Choice)]
enum Retention {
   #[choice(value = "1", label = "1 day")]
   Day,
   #[choice(value = "7", label = "7 days")]
   Week,
   #[choice(value = "30", label = "30 days")]
   Month,
   #[choice(value = "0", label = "Forever")]
   Forever,
}

impl Retention {
   const fn days(self) -> u64 {
      match self {
         Self::Day => 1,
         Self::Week => 7,
         Self::Month => 30,
         Self::Forever => 0,
      }
   }
}

/// The settings with Valenced's keys and defaults. `define_settings` lays the
/// page out with the buttons the derive has no field for.
#[derive(Clone, sunbird_sdk::Settings)]
struct Options {
   #[setting(key = "logDeletes", title = "Log deletions", default = true)]
   log_deletes:            bool,
   #[setting(key = "logEdits", title = "Log edits", default = true)]
   log_edits:              bool,
   #[setting(key = "skipBots", title = "Skip bots", default = true)]
   skip_bots:              bool,
   #[setting(key = "skipSelf", title = "Skip my messages", default = true)]
   skip_self:              bool,
   #[setting(key = "captureMode", title = "Capture mode", default = CaptureMode::All)]
   capture_mode:           CaptureMode,
   #[setting(key = "cacheLimit", title = "Maximum cached messages", default = 20000.0)]
   cache_limit:            f64,
   #[setting(
      key = "messageStyle",
      title = "Deleted and edited messages",
      default = MessageStyle::Highlight
   )]
   message_style:          MessageStyle,
   #[setting(
      key = "quoteAuthorAs",
      title = "Replies to deleted messages",
      default = QuoteAuthorAs::Mention
   )]
   quote_author_as:        QuoteAuthorAs,
   #[setting(key = "showTag", title = "Show a tag next to the name", default = false)]
   show_tag:               bool,
   #[setting(key = "retainDeleted", title = "Keep deleted messages visible", default = true)]
   retain_deleted:         bool,
   #[setting(
      key = "fillDeletedReplies",
      title = "Show deleted messages in replies",
      default = true
   )]
   fill_deleted_replies:   bool,
   #[setting(key = "showInlineEdits", title = "Show previous versions in chat", default = true)]
   show_inline_edits:      bool,
   #[setting(key = "colorDeletedUsername", title = "Color deleted usernames", default = true)]
   color_deleted_username: bool,
   #[setting(key = "keepAttachments", title = "Keep removed attachments", default = true)]
   keep_attachments:       bool,
   #[setting(key = "showDeletedTime", title = "Show deletion time", default = false)]
   show_deleted_time:      bool,
   #[setting(key = "showEditTime", title = "Show edit time", default = false)]
   show_edit_time:         bool,
   #[setting(key = "showSeconds", title = "Show seconds in times", default = false)]
   show_seconds:           bool,
   #[setting(key = "use12HourClock", title = "Use a 12-hour clock", default = false)]
   use_12_hour_clock:      bool,
   #[setting(
      key = "onlySelectedServers",
      title = "Ignore all servers except…",
      default = false
   )]
   only_selected_servers:  bool,
   #[setting(key = "keepDMs", title = "Log DMs and group DMs", default = true)]
   keep_dms:               bool,
   #[setting(key = "ignoreUsers", title = "Other ignored user IDs", default = "")]
   ignore_users:           String,
   #[setting(key = "ignoreChannels", title = "Other ignored channel IDs", default = "")]
   ignore_channels:        String,
   #[setting(key = "ignoreGuilds", title = "Other ignored server IDs", default = "")]
   ignore_guilds:          String,
   #[setting(key = "persist", title = "Save history across restarts", default = true)]
   persist:                bool,
   #[setting(key = "rememberReceived", title = "Remember new messages", default = true)]
   remember_received:      bool,
   #[setting(key = "retentionDays", title = "History retention", default = Retention::Week)]
   retention_days:         Retention,
}

impl Options {
   fn limit(&self) -> usize {
      let limit = if self.cache_limit.is_finite() {
         self.cache_limit.clamp(100.0, 200_000.0)
      } else {
         20_000.0
      };
      // In range, so the cast is exact.
      limit as usize
   }

   fn clock(&self, at: u64) -> String {
      time::clock(at, self.show_seconds, self.use_12_hour_clock)
   }
}

#[derive(Clone, Copy, PartialEq, Eq, sunbird_sdk::Tag)]
enum Hook {
   History,
   Deleted,
   Tag,
   Create,
   Update,
   Delete,
   Bulk,
   Ready,
   MessagesGet,
   DeleteConfirm,
   SendReply,
   Restore,
   Names,
   SaveRecent,
   ViewHistory,
   ViewLogged,
   CompareEdits,
   RemoveEdits,
   RemoveLogged,
   IgnoreUser,
   UnignoreUser,
   /// Redraws an open page after the journal changed.
   Refresh,
}

const CHANGES_LIMIT: usize = 50;
const RESTORE_DELAY_MS: u32 = 300;
const RECENT_DELAY_MS: u32 = 15_000;
const SAVED: &str = "history:";
const RECENT: &str = "recent:";
/// Valenced keeps at most this many journal entries.
const SAVED_LIMIT: usize = 2000;
const SAVED_CHARS: usize = 1_500_000;
const RECENT_LIMIT: usize = 2000;
const RECENT_CHARS: usize = 1_500_000;

/// Valenced's default colors.
const RED: &str = "#ED4245";
const GREY: &str = "#A0A3AA";

#[derive(Clone, Debug, sunbird_sdk::FromJson, sunbird_sdk::ToJson)]
struct AttachmentData {
   id:       u64,
   filename: String,
}

#[derive(Clone, Debug, sunbird_sdk::FromJson, sunbird_sdk::ToJson)]
struct Change {
   text:    String,
   removed: bool,
   at:      u64,
}

#[derive(Clone, Debug, Default, sunbird_sdk::FromJson, sunbird_sdk::ToJson)]
struct Entry {
   #[json(default)]
   content:     String,
   #[json(default)]
   attachments: Vec<AttachmentData>,
   #[json(default)]
   changes:     Vec<Change>,
   deleted_at:  Option<u64>,
   channel:     Option<u64>,
   guild:       Option<u64>,
   author:      Option<u64>,
   #[json(default)]
   bot:         Option<bool>,
   message:     Option<String>,
}

#[derive(Clone, Debug, sunbird_sdk::FromJson, sunbird_sdk::ToJson)]
struct SavedRow {
   id:          u64,
   content:     String,
   attachments: Vec<AttachmentData>,
   changes:     Vec<Change>,
   deleted_at:  Option<u64>,
   channel:     Option<u64>,
   guild:       Option<u64>,
   author:      Option<u64>,
   #[json(default)]
   bot:         Option<bool>,
   message:     Option<String>,
}

impl SavedRow {
   fn of(id: u64, entry: &Entry) -> Self {
      Self {
         id,
         content: entry.content.clone(),
         attachments: entry.attachments.clone(),
         changes: entry.changes.clone(),
         deleted_at: entry.deleted_at,
         channel: entry.channel,
         guild: entry.guild,
         author: entry.author,
         bot: entry.bot,
         message: entry.message.clone(),
      }
   }
}

/// Someone or somewhere ignored from the message menu or the Ignored page.
#[derive(Clone, Debug, sunbird_sdk::FromJson, sunbird_sdk::ToJson)]
struct Target {
   id:    u64,
   /// `user`, `channel`, `DM` or `server`, as Valenced names them.
   scope: String,
   name:  String,
}

/// History's search and filters, as Valenced's `HistoryFilter`. An empty
/// string is the default choice (`all`, `any`, `newest`).
#[derive(Clone, Debug, Default, PartialEq, sunbird_sdk::FromJson, sunbird_sdk::ToJson)]
struct HistoryFilter {
   #[json(default)]
   query:          String,
   /// `edited` or `deleted`.
   #[json(default)]
   kind:           String,
   /// Names or ids, separated by commas; a leading ! or - leaves one out.
   #[json(default)]
   author:         String,
   #[json(default)]
   channel:        String,
   #[json(default)]
   server:         String,
   /// `YYYY-MM-DD`, for the `custom` range.
   #[json(default)]
   from:           String,
   #[json(default)]
   to:             String,
   /// `servers` or `dms`.
   #[json(default)]
   place:          String,
   /// `people`, `bots`, `me` or `others`.
   #[json(default)]
   sender:         String,
   /// `hour`, `today`, `day`, `week`, `month` or `custom`.
   #[json(default)]
   range:          String,
   #[json(default)]
   has:            Vec<String>,
   /// `oldest`, `author`, `channel` or `longest`.
   #[json(default)]
   sort:           String,
   #[json(default)]
   case_sensitive: bool,
   #[json(default)]
   whole_word:     bool,
   #[json(default)]
   regex:          bool,
}

#[derive(Clone, Debug, sunbird_sdk::FromJson, sunbird_sdk::ToJson)]
struct SavedFilter {
   name:   String,
   filter: HistoryFilter,
}

/// The five colors Valenced lets you pick, as `#RRGGBB`.
#[derive(Clone, Debug, Default, sunbird_sdk::FromJson, sunbird_sdk::ToJson)]
struct Colors {
   #[json(default)]
   deleted_message:   String,
   #[json(default)]
   edited_message:    String,
   #[json(default)]
   deleted_name:      String,
   #[json(default)]
   deleted_highlight: String,
   #[json(default)]
   edited_highlight:  String,
}

/// One of [`Colors`], for the Colors page.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ColorSlot {
   DeletedMessage,
   EditedMessage,
   DeletedName,
   DeletedHighlight,
   EditedHighlight,
}

impl ColorSlot {
   const ALL: [Self; 5] = [
      Self::DeletedMessage,
      Self::EditedMessage,
      Self::DeletedName,
      Self::DeletedHighlight,
      Self::EditedHighlight,
   ];

   const fn title(self) -> &'static str {
      match self {
         Self::DeletedMessage => "Deleted message color",
         Self::EditedMessage => "Edited message color",
         Self::DeletedName => "Deleted username color",
         Self::DeletedHighlight => "Deleted highlight color",
         Self::EditedHighlight => "Edited highlight color",
      }
   }

   const fn fallback(self) -> &'static str {
      match self {
         Self::EditedMessage | Self::EditedHighlight => GREY,
         _ => RED,
      }
   }
}

impl Colors {
   fn get(&self, slot: ColorSlot) -> String {
      let value = match slot {
         ColorSlot::DeletedMessage => &self.deleted_message,
         ColorSlot::EditedMessage => &self.edited_message,
         ColorSlot::DeletedName => &self.deleted_name,
         ColorSlot::DeletedHighlight => &self.deleted_highlight,
         ColorSlot::EditedHighlight => &self.edited_highlight,
      };
      hex(value).map_or_else(|| slot.fallback().to_owned(), |_| value.to_ascii_uppercase())
   }

   fn set(&mut self, slot: ColorSlot, value: String) {
      *match slot {
         ColorSlot::DeletedMessage => &mut self.deleted_message,
         ColorSlot::EditedMessage => &mut self.edited_message,
         ColorSlot::DeletedName => &mut self.deleted_name,
         ColorSlot::DeletedHighlight => &mut self.deleted_highlight,
         ColorSlot::EditedHighlight => &mut self.edited_highlight,
      } = value;
   }

   /// `slot` as `0xAARRGGBB` for decorations.
   fn argb(&self, slot: ColorSlot) -> u32 {
      0xFF00_0000 | hex(&self.get(slot)).unwrap_or(0x00ED_4245)
   }
}

/// `#RRGGBB` as `0xRRGGBB`.
fn hex(text: &str) -> Option<u32> {
   let digits = text.trim().strip_prefix('#')?;
   (digits.len() == 6 && digits.chars().all(|c| c.is_ascii_hexdigit()))
      .then(|| u32::from_str_radix(digits, 16).ok())
      .flatten()
}

/// What History shows: one edit or one deletion.
#[derive(Clone, Debug)]
struct Item {
   id:            u64,
   deleted:       bool,
   at:            u64,
   before:        String,
   after:         Option<String>,
   /// An edit that only took attachments off.
   files_removed: bool,
   channel:       Option<u64>,
   guild:         Option<u64>,
   author:        Option<u64>,
   name:          String,
   bot:           bool,
   mine:          bool,
   link:          bool,
   media:         bool,
   embed:         bool,
   sticker:       bool,
   ping:          bool,
   everyone:      bool,
   reply:         bool,
}

thread_local! {
   static STATE: RefCell<State> = RefCell::new(State::new());
   static OPTIONS: RefCell<Option<Options>> = const { RefCell::new(None) };
   static HOOKS: RefCell<Vec<Subscription>> = const { RefCell::new(Vec::new()) };
   static INTERCEPTORS: RefCell<Vec<sunbird::plugin::discord::Interceptor>> = const { RefCell::new(Vec::new()) };
   static HISTORY: RefCell<Option<Decorator>> = const { RefCell::new(None) };
   static DELETED: RefCell<Option<Decorator>> = const { RefCell::new(None) };
   static TAG: RefCell<Option<Decorator>> = const { RefCell::new(None) };
   static MENU: RefCell<Vec<Action>> = const { RefCell::new(Vec::new()) };
   static NAMES: RefCell<Names> = RefCell::new(Names::default());
   static IGNORED: RefCell<Vec<Target>> = const { RefCell::new(Vec::new()) };
   static SERVERS: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
   static COLORS: RefCell<Colors> = RefCell::new(Colors::default());
   /// Each channel's server, or `None` for a DM, as gateway events tell. Apart
   /// from [`STATE`] so the filters can read it while that is borrowed.
   static CHANNEL_GUILDS: RefCell<HashMap<u64, Option<u64>>> = RefCell::new(HashMap::new());
   /// Whether the host draws Discord markup under messages, naming mentions
   /// and dating timestamps itself.
   static HOST_MARKUP: Flag<bool> = const { Flag::new(false) };
}

/// The settings, read once and kept until one changes.
fn opts() -> Options {
   OPTIONS.with_borrow_mut(|options| options.get_or_insert_with(Options::load).clone())
}

fn colors() -> Colors {
   COLORS.with_borrow(Clone::clone)
}

/// The decoration whose text the host draws as Discord markup. Hosts from
/// before it refuse the name, and then this plugin draws plain text itself.
const MARKUP: &str = "message-content-markup";

/// Names for the mentions in edit history, read from Phoenix's cache once each.
#[derive(Default)]
struct Names {
   users:    HashMap<u64, String>,
   /// Server nicknames by server and user.
   nicks:    HashMap<(u64, u64), String>,
   channels: HashMap<u64, String>,
   roles:    HashMap<u64, String>,
   /// Mentions already looked up, by server (0 outside one), found or not.
   asked:    HashSet<(u64, markup::Mention)>,
}

/// Names kept before they are all dropped, so the maps stay bounded.
const NAMES_LIMIT: usize = 4096;

impl Names {
   fn len(&self) -> usize {
      self.users.len() + self.nicks.len() + self.channels.len() + self.roles.len()
   }
}

/// [`Names`] as seen from one server, where nicknames win like in Discord.
struct InGuild<'a> {
   names: &'a Names,
   guild: Option<u64>,
}

impl markup::Names for InGuild<'_> {
   fn user(&self, id: u64) -> Option<&str> {
      self
         .guild
         .and_then(|guild| self.names.nicks.get(&(guild, id)))
         .or_else(|| self.names.users.get(&id))
         .map(String::as_str)
   }

   fn channel(&self, id: u64) -> Option<&str> {
      self.names.channels.get(&id).map(String::as_str)
   }

   fn role(&self, id: u64) -> Option<&str> {
      self.names.roles.get(&id).map(String::as_str)
   }
}

struct State {
   seen:           HashMap<u64, Entry>,
   account:        Option<u64>,
   /// New messages received since start, for Check message capture.
   received:       u64,
   /// Channels whose messages were loaded, for the Loaded capture mode.
   loaded:         HashSet<u64>,
   /// A save of the message cache is waiting.
   recent_queued:  bool,
}

impl State {
   fn slot(&mut self, id: u64, limit: usize) -> &mut Entry {
      if !self.seen.contains_key(&id) && self.seen.len() >= limit {
         self.evict(limit);
      }
      self.seen.entry(id).or_default()
   }

   /// Drops the oldest eighth of the kept messages, those without history
   /// first.
   fn evict(&mut self, limit: usize) {
      let mut ids = self
         .seen
         .iter()
         .map(|(id, entry)| (has_history(entry), *id))
         .collect::<Vec<_>>();
      ids.sort_unstable();
      for (_, id) in ids.into_iter().take((limit / 8).max(1)) {
         self.seen.remove(&id);
      }
   }

   fn new() -> State {
      State {
         seen:           HashMap::new(),
         account:        None,
         received:       0,
         loaded:         HashSet::new(),
         recent_queued:  false,
      }
   }
}

/// `guild`, or the server learned for `channel` (`Some(None)` for a DM).
fn guild_of(channel: Option<u64>, guild: Option<u64>) -> Option<Option<u64>> {
   if guild.is_some() {
      return Some(guild);
   }
   channel.and_then(|channel| CHANNEL_GUILDS.with_borrow(|guilds| guilds.get(&channel).copied()))
}

fn excluded_id(list: &str, id: Option<u64>) -> bool {
   id.is_some_and(|id| {
      let id = id.to_string();
      list.split(|c: char| c == ',' || c.is_ascii_whitespace())
         .any(|value| value == id)
   })
}

fn ignored_target(id: Option<u64>) -> bool {
   id.is_some_and(|id| IGNORED.with_borrow(|targets| targets.iter().any(|target| target.id == id)))
}

fn desktop() -> bool {
   matches!(
      running_on(),
      Platform::Windows | Platform::Linux | Platform::Macos
   )
}

/// Whether the server and DM filters skip a place. A place whose server is
/// not known yet is kept rather than guessed.
fn place_skipped(options: &Options, channel: Option<u64>, guild: Option<u64>) -> bool {
   let known = guild_of(channel, guild);
   match known {
      Some(Some(guild)) => {
         options.only_selected_servers && !SERVERS.with_borrow(|servers| servers.contains(&guild))
      },
      Some(None) => !options.keep_dms,
      None => false,
   }
}

fn excluded(
   options: &Options,
   author: Option<u64>,
   channel: Option<u64>,
   guild: Option<u64>,
   bot: Option<bool>,
) -> bool {
   (options.skip_bots && bot == Some(true))
      || excluded_id(&options.ignore_users, author)
      || excluded_id(&options.ignore_channels, channel)
      || excluded_id(&options.ignore_guilds, guild)
      || ignored_target(author)
      || ignored_target(channel)
      || ignored_target(guild)
      || place_skipped(options, channel, guild)
}

/// Whether the ignore settings hide a kept entry, checked each time one is
/// shown, restored or saved so turning a setting on applies to what is already
/// kept. Under `skipSelf` an entry with no author stays, since it may be
/// someone else's.
fn excluded_entry(options: &Options, entry: &Entry, account: Option<u64>) -> bool {
   (options.skip_self && (account.is_none() || entry.author == account))
      || excluded(options, entry.author, entry.channel, entry.guild, entry.bot)
}

fn ignored(options: &Options, message: &Message) -> bool {
   let author = message.author();
   message.flags().contains(MessageFlags::EPHEMERAL)
      || excluded(
         options,
         author.as_ref().and_then(|author| author.id()),
         message.channel(),
         message.guild(),
         Some(author.is_some_and(|author| author.bot())),
      )
}

/// Whether the capture mode watches `channel`: every channel, or in Loaded
/// mode the open one and those whose messages were loaded.
fn watched(options: &Options, channel: Option<u64>) -> bool {
   if options.capture_mode == CaptureMode::All {
      return true;
   }
   let Some(channel) = channel else {
      return true;
   };
   current_place().channel == Some(channel)
      || STATE.with_borrow(|state| state.loaded.contains(&channel))
}

/// Whether `skipSelf` skips `author`'s message. Until the account is known
/// it skips every message rather than guess.
fn own(options: &Options, author: Option<u64>, account: Option<u64>) -> bool {
   options.skip_self
      && !matches!((author, account), (Some(author), Some(account)) if author != account)
}

/// The cached channel key has a zero guild prefix for DMs.
async fn channel_guild(channel: u64) -> Option<Option<u64>> {
   let rows = sql(
      "SELECT k FROM channels WHERE k LIKE ? LIMIT 1".to_owned(),
      vec![format!("%:{channel:020}")],
   )
   .await
   .inspect_err(|err| write(Level::Warn, &format!("reading channel {channel}: {err:?}")))
   .ok()?;
   let Cell::Text(key) = rows.rows.first()?.first()? else {
      return None;
   };
   let (guild, _) = key.split_once(':')?;
   let guild = guild.parse().ok()?;
   let guild = (guild != 0).then_some(guild);
   CHANNEL_GUILDS.with_borrow_mut(|guilds| guilds.insert(channel, guild));
   Some(guild)
}

/// Mentions stay, since Phoenix names mentioned users from them when it draws a
/// restored copy, and so does the replied-to message. `member` goes, since a
/// saved one would put stale roles and nicknames back into Phoenix's member
/// store.
const UNUSED_FIELDS: [&str; 10] = [
   "member",
   "reactions",
   "interaction",
   "interaction_metadata",
   "components",
   "resolved",
   "thread",
   "application",
   "activity",
   "call",
];

const UNUSED_AUTHOR_FIELDS: [&str; 5] = [
   "avatar_decoration_data",
   "collectibles",
   "clan",
   "primary_guild",
   "display_name_styles",
];

/// A copy of the message without what a restore never draws, here and in the
/// message it replies to.
fn slim_json(message: &Message, previous: Option<&str>) -> Option<String> {
   let json = message.json();
   let copy = if let Some(copy) = previous.and_then(Value::parse) {
      // Gateway edits are partial. Keep the fields needed to restore the full message.
      for (key, value) in json.entries() {
         copy.set(&key, &value.to_text());
      }
      copy
   } else {
      Value::parse(&json.to_text())?
   };
   copy.get("timestamp")?.text()?;
   copy.get("author")?.get("id")?.unsigned()?;
   let unused = UNUSED_FIELDS
      .iter()
      .chain(&UNUSED_AUTHOR_FIELDS)
      .map(|&key| key.to_owned())
      .collect::<Vec<_>>();
   copy.remove_deep(&unused, None);
   Some(copy.to_text())
}

fn edited_timestamp(snapshot: &str) -> Option<String> {
   let ts = Value::parse(snapshot)?.get("edited_timestamp")?.text()?;
   if let Some(base) = ts.strip_suffix('Z') {
      Some(format!("{base}+00:00"))
   } else {
      Some(ts)
   }
}

fn attachments_of(message: &Message) -> Vec<AttachmentData> {
   message
      .attachments()
      .iter()
      .filter_map(|attachment| {
         Some(AttachmentData {
            id:       attachment.id()?,
            filename: attachment.filename().unwrap_or_default(),
         })
      })
      .collect()
}

/// Keeps `message` as the latest known version. A newer version of a known
/// message, as a page loaded after time offline brings, is logged as an edit.
/// Returns whether something worth saving changed.
fn remember(message: &Message) -> bool {
   let (Some(id), Some(content), Some(snapshot)) =
      (message.id(), message.content(), slim_json(message, None))
   else {
      return false;
   };
   let user = message.author();
   let author = user.as_ref().and_then(|author| author.id());
   let options = opts();
   let limit = options.limit();
   let edited = STATE.with_borrow_mut(|state| {
      if own(&options, author, state.account) {
         return false;
      }
      let entry = state.slot(id, limit);
      let mut edited = false;
      if let Some(existing) = entry.message.as_deref() {
         let (old, new) = (edited_timestamp(existing), edited_timestamp(&snapshot));
         if existing == snapshot || old > new {
            return false;
         }
         // An edit this plugin missed, seen in a page loaded later.
         if options.log_edits && new > old && entry.content != content && !entry.content.is_empty() {
            entry.changes.push(Change {
               text:    entry.content.clone(),
               removed: false,
               at:      now(),
            });
            if entry.changes.len() > CHANGES_LIMIT {
               entry.changes.drain(..entry.changes.len() - CHANGES_LIMIT);
            }
            edited = true;
         }
      }
      entry.content = content;
      entry.attachments = attachments_of(message);
      entry.channel = message.channel().or(entry.channel);
      entry.guild = message.guild().or(entry.guild);
      entry.author = author.or(entry.author);
      if let Some(user) = user {
         entry.bot = Some(user.bot());
      }
      entry.message = Some(snapshot);
      edited || has_history(entry)
   });
   if edited {
      redraw(id);
   }
   queue_recent();
   edited
}

fn last_at(entry: &Entry) -> u64 {
   let mut at = entry.deleted_at.unwrap_or(0);
   for change in &entry.changes {
      at = at.max(change.at);
   }
   at
}

fn has_history(entry: &Entry) -> bool {
   entry.deleted_at.is_some() || !entry.changes.is_empty()
}

/// Keeps the newest rows that fit `limit` and `chars` once written.
fn fit(mut rows: Vec<SavedRow>, limit: usize, chars: usize) -> Vec<SavedRow> {
   if rows.len() > limit {
      rows = rows.split_off(rows.len() - limit);
   }
   while !rows.is_empty() && rows.to_json().len() > chars {
      let drop = rows.len().div_ceil(8);
      rows.drain(..drop);
   }
   rows
}

fn save() {
   read_account();
   let Some(account) = STATE.with_borrow(|state| state.account) else {
      return;
   };
   let options = opts();
   if !options.persist {
      return;
   }
   let oldest_kept = cutoff(&options);
   let rows = STATE.with_borrow(|state| {
      let mut rows = state
         .seen
         .iter()
         .filter(|(_, entry)| {
            has_history(entry)
               && last_at(entry) >= oldest_kept
               && !excluded_entry(&options, entry, state.account)
         })
         .map(|(id, entry)| SavedRow::of(*id, entry))
         .collect::<Vec<_>>();
      rows.sort_by_key(last_at_row);
      rows
   });
   let rows = fit(rows, SAVED_LIMIT, SAVED_CHARS);
   let key = format!("{SAVED}{account}");
   if rows.is_empty() {
      storage::delete(&key);
      return;
   }
   if let Err(err) = storage::set(&key, &rows.to_json()) {
      write(Level::Warn, &format!("saving history: {err}"));
   }
}

/// Asks for a save of the message cache once the next quiet spell ends.
fn queue_recent() {
   let queue = STATE.with_borrow_mut(|state| !std::mem::replace(&mut state.recent_queued, true));
   if queue {
      defer(Hook::SaveRecent.into(), 0);
   }
}

/// Saves the messages without history, so a message received before a
/// restart can still be logged when it is edited or deleted after it.
fn save_recent() {
   STATE.with_borrow_mut(|state| state.recent_queued = false);
   let options = opts();
   let Some(account) = STATE.with_borrow(|state| state.account) else {
      return;
   };
   let key = format!("{RECENT}{account}");
   if !options.remember_received {
      storage::delete(&key);
      return;
   }
   let rows = STATE.with_borrow(|state| {
      let mut rows = state
         .seen
         .iter()
         .filter(|(_, entry)| !has_history(entry) && entry.message.is_some())
         .map(|(id, entry)| SavedRow::of(*id, entry))
         .collect::<Vec<_>>();
      // Snowflakes grow with time, so the newest go last.
      rows.sort_by_key(|row| row.id);
      rows
   });
   let rows = fit(rows, RECENT_LIMIT, RECENT_CHARS);
   if rows.is_empty() {
      storage::delete(&key);
   } else if let Err(err) = storage::set(&key, &rows.to_json()) {
      write(Level::Warn, &format!("saving the message cache: {err}"));
   }
}

fn last_at_row(row: &SavedRow) -> u64 {
   let mut at = row.deleted_at.unwrap_or(0);
   for change in &row.changes {
      at = at.max(change.at);
   }
   at
}

fn erase(prefix: &str) {
   for key in storage::keys() {
      if key.starts_with(prefix) {
         storage::delete(&key);
      }
   }
}

fn cutoff(options: &Options) -> u64 {
   let days = options.retention_days.days();
   if days > 0 {
      now().saturating_sub(days * DAY)
   } else {
      0
   }
}

/// A saved row as an entry, or `None` when it is broken, too old or ignored.
fn restored(options: &Options, row: SavedRow, oldest_kept: u64) -> Option<(u64, Entry)> {
   if has_history_row(&row) && last_at_row(&row) < oldest_kept {
      return None;
   }
   if !row.changes.iter().all(|change| change.at > 0) {
      return None;
   }
   let snapshot = row.message.as_deref().and_then(Value::parse);
   let bot = row.bot.or_else(|| {
      let author = snapshot.as_ref()?.get("author")?;
      author.get("id")?.unsigned()?;
      Some(author.get("bot").and_then(|flag| flag.boolean()).unwrap_or(false))
   });
   if excluded(options, row.author, row.channel, row.guild, bot) {
      return None;
   }
   let message = row.message.filter(|_| {
      snapshot.is_some_and(|value| {
         value.get("id").and_then(|id| id.unsigned()) == Some(row.id)
            && value.get("timestamp").and_then(|value| value.text()).is_some()
            && value
               .get("author")
               .and_then(|author| author.get("id"))
               .and_then(|id| id.unsigned())
               == row.author
            && row.author.is_some()
      })
   });
   Some((row.id, Entry {
      content: row.content,
      attachments: row.attachments,
      changes: row.changes,
      deleted_at: row.deleted_at,
      channel: row.channel,
      guild: row.guild,
      author: row.author,
      bot,
      message,
   }))
}

const fn has_history_row(row: &SavedRow) -> bool {
   row.deleted_at.is_some() || !row.changes.is_empty()
}

/// Follows the account in front and adds its saved history and messages.
fn bind(id: Option<u64>) {
   let Some(id) = id else {
      return;
   };
   if STATE.with_borrow_mut(|state| state.account.replace(id)) == Some(id) {
      return;
   }
   let options = opts();
   let oldest_kept = cutoff(&options);
   let limit = options.limit();
   let mut keys = Vec::new();
   if options.persist {
      keys.push(format!("{SAVED}{id}"));
   }
   if options.remember_received {
      keys.push(format!("{RECENT}{id}"));
   }
   for key in keys {
      let Some(rows) = storage::get(&key).and_then(|text| Vec::<SavedRow>::parse(&text)) else {
         continue;
      };
      STATE.with_borrow_mut(|state| {
         for row in rows {
            if state.seen.contains_key(&row.id) || state.seen.len() >= limit {
               continue;
            }
            if let Some((id, entry)) = restored(&options, row, oldest_kept) {
               state.seen.insert(id, entry);
            }
         }
      });
   }
}

fn read_account() {
   bind(current_user());
}

fn ensure_account() {
   if STATE.with_borrow(|state| state.account.is_none()) {
      read_account();
   }
}

/// `text` with Discord's markdown and token characters escaped, for names
/// shown as they are.
fn escape(text: &str) -> String {
   let mut out = String::with_capacity(text.len());
   for c in text.chars() {
      if "\\*_~|`<>[]#-:@".contains(c) {
         out.push('\\');
      }
      out.push(c);
   }
   out
}

/// `text` then `note`, on a line of its own after a heading, subtext or code
/// block, which would otherwise draw it in their style.
fn after(text: &str, note: &str) -> String {
   let last = text.lines().last().unwrap_or_default().trim();
   if last.starts_with('#') || last.starts_with("-# ") || last.ends_with("```") {
      format!("{text}\n{note}")
   } else {
      format!("{text} · {note}")
   }
}

/// The time each version was current from: the message's own time for the
/// first, the edit before it for the rest.
fn version_times(id: u64, entry: &Entry) -> Vec<u64> {
   let mut from = time::sent_at(id);
   entry
      .changes
      .iter()
      .map(|change| {
         let shown = from;
         if !change.removed {
            from = change.at;
         }
         shown
      })
      .collect()
}

/// The edit history as Discord markup.
fn history_markup(id: u64, entry: &Entry, options: &Options) -> String {
   entry
      .changes
      .iter()
      .zip(version_times(id, entry))
      .map(|(change, from)| {
         if change.removed {
            format!("Removed {} · {}", escape(&change.text), options.clock(change.at))
         } else if change.text.trim().is_empty() {
            "(empty)".to_owned()
         } else if options.show_edit_time {
            after(&change.text, &format!("({})", options.clock(from)))
         } else {
            change.text.clone()
         }
      })
      .collect::<Vec<_>>()
      .join("\n")
}

fn history_text(id: u64, entry: &Entry, options: &Options, names: &impl markup::Names) -> String {
   let at = now();
   entry
      .changes
      .iter()
      .zip(version_times(id, entry))
      .map(|(change, from)| {
         if change.removed {
            format!("Removed {} · {}", change.text, options.clock(change.at))
         } else {
            let text = markup::plain(&change.text, names, at);
            let text = if text.trim().is_empty() {
               "(empty)".to_owned()
            } else {
               text
            };
            if options.show_edit_time {
               format!("{text} ({})", options.clock(from))
            } else {
               text
            }
         }
      })
      .collect::<Vec<_>>()
      .join("\n")
}

/// Marks message `id` deleted. Returns whether it was logged.
fn mark_deleted(id: u64, channel: Option<u64>, guild: Option<u64>) -> bool {
   let options = opts();
   let limit = options.limit();
   // Desktop draws the deleted mark on rows Phoenix loaded from its cache,
   // which never passed through this plugin, so it keeps those without an
   // author.
   let desktop = desktop();
   let history = STATE.with_borrow_mut(|state| {
      // Mobile shows the saved copy, so an entry without one lets the delete through.
      let (author, bot, channel, guild) = match state.seen.get(&id) {
         Some(entry) if desktop || (entry.message.is_some() && entry.author.is_some()) => {
            (
               entry.author,
               entry.bot,
               channel.or(entry.channel),
               guild.or(entry.guild),
            )
         },
         None if desktop => (None, None, channel, guild),
         _ => return None,
      };
      if own(&options, author, state.account) || excluded(&options, author, channel, guild, bot) {
         return None;
      }
      let entry = state.slot(id, limit);
      entry.channel = channel;
      entry.guild = guild;
      entry.deleted_at.get_or_insert_with(now);
      Some(())
   });
   if history.is_none() {
      return false;
   }
   redraw(id);
   pages::journal_changed();
   true
}

/// Takes back a deleted mark when a delete this client started did not reach
/// the server.
fn unmark_deleted(id: u64) {
   let unmarked = STATE.with_borrow_mut(|state| {
      state
         .seen
         .get_mut(&id)
         .is_some_and(|entry| entry.deleted_at.take().is_some())
   });
   if !unmarked {
      return;
   }
   redraw(id);
   save();
}

fn decorators() -> [&'static std::thread::LocalKey<RefCell<Option<Decorator>>>; 3] {
   [&HISTORY, &DELETED, &TAG]
}

fn redraw(id: u64) {
   for decorator in decorators() {
      decorator.with_borrow(|decorator| {
         if let Some(decorator) = decorator.as_ref() {
            decorator.invalidate(Some(id));
         }
      });
   }
}

fn redraw_all() {
   for decorator in decorators() {
      decorator.with_borrow(|decorator| {
         if let Some(decorator) = decorator.as_ref() {
            decorator.invalidate(None);
         }
      });
   }
}

/// Takes a kept copy of a deleted message out of Phoenix's store. The plugin
/// dropped the delete that would have done it, and a queued one reaches no
/// plugin, so it is not kept again.
fn take_down(id: u64, channel: Option<u64>, guild: Option<u64>) {
   let Some(channel) = channel else {
      return;
   };
   let guild = guild.map_or_else(String::new, |guild| format!(r#","guild_id":"{guild}""#));
   let delete = format!(r#"{{"id":"{id}","channel_id":"{channel}"{guild}}}"#);
   if enqueue(Event::MessageDelete.name(), &delete).is_err() {
      write(Level::Warn, "Could not take down a kept message");
   }
}

/// Drops message `id`'s deleted mark and edit history, or only its edits.
/// Returns whether anything went. The caller saves.
fn forget(id: u64, edits_only: bool) -> bool {
   let gone = STATE.with_borrow_mut(|state| {
      let entry = state.seen.get_mut(&id).filter(|entry| has_history(entry))?;
      if edits_only || entry.deleted_at.is_none() {
         let had = !entry.changes.is_empty();
         entry.changes.clear();
         return had.then_some(None);
      }
      let (channel, guild) = (entry.channel, entry.guild);
      state.seen.remove(&id);
      Some(Some((channel, guild)))
   });
   let Some(deleted) = gone else {
      return false;
   };
   redraw(id);
   if let Some((channel, guild)) = deleted {
      take_down(id, channel, guild);
   }
   true
}

fn remove(id: u64, edits_only: bool) {
   if forget(id, edits_only) {
      save();
      pages::journal_changed();
   }
}

/// Forgets every logged message and the message cache, saved copies too.
fn clear_everything() {
   let ids = STATE.with_borrow(|state| {
      state
         .seen
         .iter()
         .filter(|(_, entry)| has_history(entry))
         .map(|(id, _)| *id)
         .collect::<Vec<_>>()
   });
   for id in ids {
      forget(id, false);
   }
   STATE.with_borrow_mut(|state| state.seen.clear());
   erase(SAVED);
   erase(RECENT);
   pages::journal_changed();
}

async fn confirm_clear() {
   let picked = choose(
      Some("Clear everything?".to_owned()),
      Some(
         "Forgets every logged message and the messages cached on this device, saved ones \
          included."
            .to_owned(),
      ),
      vec![choice("Clear", true), choice("Cancel", false)],
   )
   .await;
   if picked == Some(0) {
      clear_everything();
      toast("Cleared the history and the message cache");
   }
}

async fn check_capture() {
   let (received, cached) = STATE.with_borrow(|state| (state.received, state.seen.len()));
   let _ = choose(
      Some("Message capture".to_owned()),
      Some(format!(
         "{received} new messages received this session · {cached} cached messages."
      )),
      vec![choice("OK", false)],
   )
   .await;
}

fn choice(label: &str, danger: bool) -> Choice {
   Choice {
      label: label.to_owned(),
      icon: None,
      danger,
   }
}

fn add_menu_row(tag: Hook, label: &str, icon: &str, danger: bool) -> Option<Action> {
   add_message_action(tag.into(), &MessageAction {
      row:         Choice {
         label: label.to_owned(),
         icon: Some(Icon::Mana(icon.to_owned())),
         danger,
      },
      priority:    0,
      conditional: true,
      children:    Vec::new(),
   })
   .inspect_err(|err| write(Level::Warn, &format!("message menu is unavailable ({err:?})")))
   .ok()
}

fn query_value<'a>(query: &'a [(String, String)], key: &str) -> Option<&'a str> {
   query
      .iter()
      .find(|(name, _)| name == key)
      .map(|(_, value)| value.as_str())
}

/// The id range a page of messages covers, as `(above, below)` bounds that
/// kept messages must fall strictly between (`None` is open).
fn page_range(page_ids: &[u64], query: &[(String, String)]) -> (Option<u64>, Option<u64>) {
   let limit = query_value(query, "limit")
      .and_then(|value| value.parse::<usize>().ok())
      .unwrap_or(50);
   let full = page_ids.len() >= limit;
   let oldest = page_ids.iter().copied().min();
   let newest = page_ids.iter().copied().max();
   if let Some(after) = query_value(query, "after").and_then(|value| value.parse::<u64>().ok()) {
      (Some(after), if full { newest } else { None })
   } else if let Some(before) = query_value(query, "before").and_then(|value| value.parse::<u64>().ok()) {
      (if full { oldest } else { None }, Some(before))
   } else if query_value(query, "around").is_some() {
      (oldest, newest)
   } else {
      (if full { oldest } else { None }, None)
   }
}

fn deleted_in(channel_id: u64, page_ids: &[u64], query: &[(String, String)]) -> Vec<Value> {
   let options = opts();
   if !options.log_deletes || !options.retain_deleted {
      return Vec::new();
   }
   let (low, high) = page_range(page_ids, query);
   let shown = page_ids.iter().copied().collect::<HashSet<_>>();
   STATE.with_borrow(|state| {
      state
         .seen
         .iter()
         .filter(|(id, entry)| {
            entry.deleted_at.is_some()
               && entry.channel == Some(channel_id)
               && !excluded_entry(&options, entry, state.account)
               && !shown.contains(id)
               && low.is_none_or(|low| **id > low)
               && high.is_none_or(|high| **id < high)
         })
         .filter_map(|(_, entry)| entry.message.as_deref().and_then(Value::parse))
         .collect()
   })
}

/// Logs as deleted the kept messages a page should hold but doesn't: deleted
/// while this device was away, or while their chat was not loaded.
fn missed_deletions(channel_id: u64, page_ids: &[u64], query: &[(String, String)]) -> bool {
   let options = opts();
   if !options.log_deletes || page_ids.len() < 2 {
      return false;
   }
   let oldest = page_ids.iter().copied().min().unwrap_or(0);
   let newest = page_ids.iter().copied().max().unwrap_or(0);
   // Only strictly inside the page: its edges may be cut by the limit.
   let _ = query;
   let shown = page_ids.iter().copied().collect::<HashSet<_>>();
   let missing = STATE.with_borrow(|state| {
      state
         .seen
         .iter()
         .filter(|(id, entry)| {
            **id > oldest
               && **id < newest
               && entry.deleted_at.is_none()
               && entry.channel == Some(channel_id)
               && entry.message.is_some()
               && !shown.contains(id)
         })
         .map(|(id, entry)| (*id, entry.guild))
         .collect::<Vec<_>>()
   });
   let mut marked = false;
   for (id, guild) in missing {
      marked |= mark_deleted(id, Some(channel_id), guild);
   }
   marked
}

/// The log's copy of the message `reply` answers, put in place of the
/// `null` Discord sends for a deleted one. Returns whether it changed.
fn fill_reply(reply: &Value) -> bool {
   let Some(target) = reply
      .get("message_reference")
      .and_then(|reference| reference.get("message_id"))
      .and_then(|id| id.unsigned())
   else {
      return false;
   };
   let missing = reply
      .get("referenced_message")
      .is_none_or(|referenced| referenced.kind() == sunbird::plugin::json::Kind::Null);
   if !missing {
      return false;
   }
   let options = opts();
   let Some(copy) = STATE.with_borrow(|state| {
      let entry = state.seen.get(&target)?;
      (!excluded_entry(&options, entry, state.account))
         .then(|| entry.message.clone())
         .flatten()
   }) else {
      return false;
   };
   reply.set("referenced_message", &copy)
}

fn newest_first(a: &Value, b: &Value) -> std::cmp::Ordering {
   let a_id = a.get("id").and_then(|id| id.unsigned()).unwrap_or(0);
   let b_id = b.get("id").and_then(|id| id.unsigned()).unwrap_or(0);
   b_id.cmp(&a_id)
}

/// The kept message a reply in `body` answers, when it was deleted and is
/// kept in chat: Discord would refuse the reply.
fn deleted_target(body: &Value) -> Option<(u64, Entry)> {
   let target = body
      .get("message_reference")?
      .get("message_id")?
      .text()
      .and_then(|id| id.parse::<u64>().ok())
      .or_else(|| body.get("message_reference")?.get("message_id")?.unsigned())?;
   let options = opts();
   if !options.retain_deleted {
      return None;
   }
   STATE.with_borrow(|state| {
      state
         .seen
         .get(&target)
         .filter(|entry| entry.deleted_at.is_some())
         .map(|entry| (target, entry.clone()))
   })
}

/// The author's name in a kept copy, else `fallback`.
fn author_name(entry: &Entry, fallback: &str) -> String {
   entry
      .message
      .as_deref()
      .and_then(Value::parse)
      .and_then(|snapshot| {
         let author = snapshot.get("author")?;
         let name = |key: &str| author.get(key)?.text().filter(|text| !text.is_empty());
         name("global_name").or_else(|| name("username"))
      })
      .unwrap_or_else(|| fallback.to_owned())
}

/// A reply to a deleted message rewritten as Valenced sends it: no reference,
/// and a quote of the message on top.
fn quote_reply(body: &Value, entry: &Entry) -> Option<String> {
   let options = opts();
   let content = body.get("content").and_then(|content| content.text()).unwrap_or_default();
   let who = match (options.quote_author_as, entry.author) {
      (QuoteAuthorAs::Mention, Some(author)) => format!("<@{author}>"),
      _ => format!("@{}", author_name(entry, "unknown")),
   };
   let files = entry.attachments.len();
   let mut quoted = entry.content.trim().to_owned();
   if files > 0 {
      let note = if files == 1 {
         "(1 attachment)".to_owned()
      } else {
         format!("({files} attachments)")
      };
      quoted = if quoted.is_empty() {
         note
      } else {
         format!("{quoted} {note}")
      };
   }
   let room = 1990usize.saturating_sub(content.chars().count() + who.chars().count() + 8);
   if quoted.chars().count() > room {
      quoted = quoted.chars().take(room.saturating_sub(1)).collect::<String>() + "…";
   }
   let quote = quoted
      .lines()
      .enumerate()
      .map(|(index, line)| {
         if index == 0 {
            format!("> {who}: {line}")
         } else {
            format!("> {line}")
         }
      })
      .collect::<Vec<_>>()
      .join("\n");
   let quote = if quote.is_empty() {
      format!("> {who}:")
   } else {
      quote
   };
   let ping_off = body
      .get("allowed_mentions")
      .and_then(|mentions| mentions.get("replied_user"))
      .and_then(|value| value.boolean())
      == Some(false);
   body.remove("message_reference");
   body.set("content", &format!("{quote}\n{content}").to_json());
   if options.quote_author_as == QuoteAuthorAs::Mention && ping_off {
      // The quoted author is not pinged; people mentioned in the text still are.
      let users = markup::mentions(&content)
         .into_iter()
         .filter_map(|mention| match mention {
            markup::Mention::User(user) => Some(user.to_string()),
            _ => None,
         })
         .collect::<Vec<_>>();
      body.set(
         "allowed_mentions",
         &format!(
            r#"{{"parse":["roles","everyone"],"users":{},"replied_user":false}}"#,
            users.to_json()
         ),
      );
   }
   Some(body.to_text())
}

/// Every edit and deletion in the log, newest first.
fn journal() -> Vec<Item> {
   ensure_account();
   let options = opts();
   let oldest_kept = cutoff(&options);
   STATE.with_borrow(|state| {
      let mut items = Vec::new();
      for (&id, entry) in &state.seen {
         if !has_history(entry)
            || last_at(entry) < oldest_kept
            || excluded_entry(&options, entry, state.account)
         {
            continue;
         }
         let snapshot = entry.message.as_deref().and_then(Value::parse);
         let list = |key: &str| {
            snapshot
               .as_ref()
               .and_then(|value| value.get(key))
               .is_some_and(|value| !value.items().is_empty())
         };
         let author = snapshot.as_ref().and_then(|value| value.get("author"));
         let pinged = snapshot
            .as_ref()
            .and_then(|value| value.get("mentions"))
            .is_some_and(|mentions| {
               mentions.items().iter().any(|user| {
                  user.get("id").and_then(|id| id.unsigned()) == state.account && state.account.is_some()
               })
            });
         let everyone = snapshot
            .as_ref()
            .and_then(|value| value.get("mention_everyone"))
            .and_then(|value| value.boolean())
            .unwrap_or(false);
         let base = Item {
            id,
            deleted: false,
            at: 0,
            before: String::new(),
            after: None,
            files_removed: false,
            channel: entry.channel,
            guild: guild_of(entry.channel, entry.guild).flatten(),
            author: entry.author,
            name: author
               .as_ref()
               .and_then(|author| {
                  let name = |key: &str| author.get(key)?.text().filter(|text| !text.is_empty());
                  name("global_name").or_else(|| name("username"))
               })
               .unwrap_or_else(|| "Unknown".to_owned()),
            bot: entry.bot.unwrap_or(false),
            mine: entry.author.is_some() && entry.author == state.account,
            link: false,
            media: list("attachments"),
            embed: list("embeds"),
            sticker: list("sticker_items"),
            ping: pinged || everyone,
            everyone,
            reply: snapshot
               .as_ref()
               .and_then(|value| value.get("message_reference"))
               .is_some_and(|reference| reference.kind() == sunbird::plugin::json::Kind::Object),
         };
         let texts = entry
            .changes
            .iter()
            .filter(|change| !change.removed)
            .map(|change| change.text.as_str())
            .chain(std::iter::once(entry.content.as_str()))
            .collect::<Vec<_>>();
         let mut version = 0;
         for change in &entry.changes {
            let mut item = base.clone();
            item.at = change.at;
            if change.removed {
               item.before = format!("Removed {}", change.text);
               item.files_removed = true;
            } else {
               item.before = change.text.clone();
               item.after = texts.get(version + 1).map(|text| (*text).to_owned());
               version += 1;
            }
            item.link = has_link(&item.before) || item.after.as_deref().is_some_and(has_link);
            items.push(item);
         }
         if let Some(at) = entry.deleted_at {
            let mut item = base;
            item.deleted = true;
            item.at = at;
            item.before = entry.content.clone();
            item.link = has_link(&item.before);
            items.push(item);
         }
      }
      items.sort_by(|a, b| b.at.cmp(&a.at));
      items
   })
}

fn has_link(text: &str) -> bool {
   text.contains("https://") || text.contains("http://")
}

/// Opens message `id` in its chat, through Discord's own link handling.
async fn jump(id: u64) {
   let found = STATE.with_borrow(|state| {
      let entry = state.seen.get(&id)?;
      Some((entry.channel, guild_of(entry.channel, entry.guild).flatten()))
   });
   let Some((Some(channel), guild)) = found else {
      toast("This channel is unavailable.");
      return;
   };
   let guild = match guild {
      Some(guild) => Some(guild),
      None => channel_guild(channel).await.flatten(),
   };
   let place = guild.map_or_else(|| "@me".to_owned(), |guild| guild.to_string());
   if open_url(&format!("https://discord.com/channels/{place}/{channel}/{id}")).is_err() {
      toast("This channel is unavailable.");
   }
}

fn shorten(text: &str, limit: usize) -> String {
   let text = text.trim();
   if text.is_empty() {
      return "(No text)".to_owned();
   }
   if text.chars().count() > limit {
      text.chars().take(limit).collect::<String>() + "…"
   } else {
      text.to_owned()
   }
}

/// Valenced's details alert for message `id`, `focus` first when given.
async fn show_details(id: u64, focus: Option<u64>) {
   let items = journal().into_iter().filter(|item| item.id == id).collect::<Vec<_>>();
   let Some(first) = focus
      .and_then(|at| items.iter().find(|item| item.at == at))
      .or_else(|| items.first())
      .cloned()
   else {
      toast("Nothing is logged for this message");
      return;
   };
   let kind = if first.deleted { "Deleted" } else { "Edited" };
   let title = format!("{} · {kind}", first.name);
   let body = if items.len() > 1 && focus.is_none() {
      items
         .iter()
         .take(5)
         .map(|item| {
            let kind = if item.deleted { "Deleted" } else { "Edited" };
            format!("{kind}: {}", shorten(&item.before, 200))
         })
         .collect::<Vec<_>>()
         .join("\n")
   } else if first.deleted || first.after.is_none() {
      shorten(&first.before, 1200)
   } else {
      format!(
         "Before\n{}\n\nAfter\n{}",
         shorten(&first.before, 600),
         shorten(first.after.as_deref().unwrap_or_default(), 600)
      )
   };
   let edits = items.iter().any(|item| !item.deleted);
   let remove_label = if edits {
      "Remove edit history"
   } else {
      "Remove from history"
   };
   let picked = choose(Some(title), Some(shorten(&body, 1200)), vec![
      choice("Jump to message", false),
      choice(remove_label, true),
      choice("Close", false),
   ])
   .await;
   match picked {
      Some(0) => jump(id).await,
      Some(1) => remove(id, edits),
      _ => {},
   }
}

/// Every version of message `id`, oldest first, for Compare edits.
fn versions(id: u64) -> Vec<String> {
   STATE.with_borrow(|state| {
      state.seen.get(&id).map_or_else(Vec::new, |entry| {
         entry
            .changes
            .iter()
            .filter(|change| !change.removed)
            .map(|change| change.text.clone())
            .chain(std::iter::once(entry.content.clone()))
            .collect()
      })
   })
}

fn save_targets() {
   let text = IGNORED.with_borrow(|targets| targets.to_json());
   if let Err(err) = storage::set("ignored", &text) {
      write(Level::Warn, &format!("saving ignored: {err}"));
   }
   redraw_all();
   pages::journal_changed();
}

fn ignore(target: Target) {
   IGNORED.with_borrow_mut(|targets| {
      targets.retain(|kept| kept.id != target.id);
      targets.push(target);
   });
   save_targets();
}

fn unignore(id: u64) {
   IGNORED.with_borrow_mut(|targets| targets.retain(|kept| kept.id != id));
   save_targets();
}

fn save_servers() {
   let ids = SERVERS.with_borrow(|servers| servers.iter().map(u64::to_string).collect::<Vec<_>>());
   if let Err(err) = storage::set("servers", &ids.to_json()) {
      write(Level::Warn, &format!("saving servers: {err}"));
   }
   redraw_all();
}

fn save_colors() {
   let text = COLORS.with_borrow(|colors| colors.to_json());
   if let Err(err) = storage::set("colors", &text) {
      write(Level::Warn, &format!("saving colors: {err}"));
   }
   redraw_all();
}

fn load_stored() {
   if let Some(targets) = storage::get("ignored").and_then(|text| Vec::<Target>::parse(&text)) {
      IGNORED.set(targets);
   }
   if let Some(ids) = storage::get("servers").and_then(|text| Vec::<String>::parse(&text)) {
      SERVERS.set(ids.iter().filter_map(|id| id.parse().ok()).collect());
   }
   if let Some(colors) = storage::get("colors").and_then(|text| Colors::parse(&text)) {
      COLORS.set(colors);
   }
}

struct MessageLogger;

#[sunbird_sdk::plugin(
   grants: [rewrite, discord_write],
   description: "Keep a local journal of edited and deleted messages, keep them visible in chat and compare edits",
   version: "3.1.0",
   author: "dariussbezy, amaanq",
   settings: Options,
)]
impl Plugin for MessageLogger {
   async fn init() -> Result<(), String> {
      load_stored();
      let options = opts();
      if !options.persist {
         erase(SAVED);
      }
      if !options.remember_received {
         erase(RECENT);
      }

      let all = Filter {
         channel: None,
         guild:   None,
         author:  None,
      };
      let hooks = vec![
         intercept(Hook::Create.into(), Event::MessageCreate.name(), all)?,
         intercept(Hook::Update.into(), Event::MessageUpdate.name(), all)?,
         intercept(Hook::Delete.into(), Event::MessageDelete.name(), all)?,
         intercept(Hook::Bulk.into(), Event::MessageDeleteBulk.name(), all)?,
         subscribe(Hook::Ready.into(), Event::Ready.name(), all)?,
      ];
      let (history, deleted) = match decorate(Hook::History.into(), MARKUP, 1) {
         Ok(history) => {
            HOST_MARKUP.set(true);
            (history, decorate(Hook::Deleted.into(), MARKUP, 1)?)
         },
         Err(_) => {
            HOST_MARKUP.set(false);
            (
               decorate(Hook::History.into(), Decoration::MessageContent.name(), 1)?,
               decorate(Hook::Deleted.into(), Decoration::MessageContent.name(), 1)?,
            )
         },
      };
      HISTORY.set(Some(history));
      DELETED.set(Some(deleted));
      // The tag next to the name: after the timestamp on phones.
      match decorate(Hook::Tag.into(), Decoration::MessageHeader.name(), 1) {
         Ok(tag) => TAG.set(Some(tag)),
         Err(err) => write(Level::Warn, &format!("message header is unavailable ({err:?})")),
      }
      let menu = [
         add_menu_row(Hook::ViewHistory, "View edit history", "PaperClock", false),
         add_menu_row(Hook::ViewLogged, "View logged message", "PaperClock", false),
         add_menu_row(Hook::CompareEdits, "Compare edits", "Transcript", false),
         add_menu_row(Hook::RemoveEdits, "Remove edit history", "Trash", true),
         add_menu_row(Hook::RemoveLogged, "Remove logged message", "Trash", true),
         add_menu_row(Hook::IgnoreUser, "Ignore this user in logger", "UserWarning", false),
         add_menu_row(Hook::UnignoreUser, "Stop ignoring this user in logger", "EyePlus", false),
      ];
      MENU.set(menu.into_iter().flatten().collect());

      let messages_get = intercept_responses(Hook::MessagesGet.into(), &Route {
         method:   Some(Method::Get),
         endpoint: Api::Messages.into(),
      });
      let delete_confirm = intercept_responses(Hook::DeleteConfirm.into(), &Route {
         method:   Some(Method::Delete),
         endpoint: Endpoint::Path(Pattern {
            prefix: "/channels/".to_owned(),
            suffix: None,
         }),
      });
      let send_reply = intercept_requests(Hook::SendReply.into(), &Route {
         method:   Some(Method::Post),
         endpoint: Api::Messages.into(),
      });
      INTERCEPTORS.set(vec![messages_get, delete_confirm, send_reply]);
      HOOKS.set(hooks);

      define_settings();
      read_account();
      Ok(())
   }

   fn rewrite(tag: u32, payload: &Payload) -> exports::sunbird::plugin::rewrite_handler::Verdict {
      use exports::sunbird::plugin::rewrite_handler::Verdict;
      ensure_account();
      let Ok(tag) = Hook::try_from(tag) else {
         return Verdict::Keep;
      };
      match tag {
         Hook::Create => {
            let Some(message) = payload.message() else {
               return Verdict::Keep;
            };
            let channel = message.channel();
            STATE.with_borrow_mut(|state| state.received += 1);
            if let Some(channel) = channel {
               // Gateway messages name their server, so none means a DM.
               let guild = message.guild();
               CHANNEL_GUILDS.with_borrow_mut(|guilds| guilds.insert(channel, guild));
            }
            let options = opts();
            if !ignored(&options, &message) && watched(&options, channel) {
               remember(&message);
            }
            if options.fill_deleted_replies {
               let value = payload.json();
               if fill_reply(&value) {
                  let _ = set_raw_json(payload, &value.to_text());
               }
            }
            Verdict::Keep
         },
         Hook::Update => update(payload),
         Hook::Delete => {
            let Some(id) = payload.id() else {
               return Verdict::Keep;
            };
            let options = opts();
            if !options.log_deletes || !watched(&options, payload.channel()) {
               return Verdict::Keep;
            }
            if mark_deleted(id, payload.channel(), payload.guild()) {
               save();
               if options.retain_deleted {
                  return Verdict::Drop;
               }
            }
            Verdict::Keep
         },
         Hook::Bulk => {
            let options = opts();
            if !options.log_deletes {
               return Verdict::Keep;
            }
            let bulk = payload.json();
            let ids = bulk
               .get("ids")
               .map(|ids| ids.items())
               .unwrap_or_default()
               .iter()
               .filter_map(|id| id.unsigned())
               .collect::<Vec<_>>();
            let channel = bulk.get("channel_id").and_then(|id| id.unsigned());
            let guild = bulk.get("guild_id").and_then(|id| id.unsigned());
            let mut remaining = Vec::new();
            let mut marked = 0;
            for id in ids {
               if mark_deleted(id, channel, guild) && options.retain_deleted {
                  marked += 1;
               } else {
                  remaining.push(id);
               }
            }
            save();
            if remaining.is_empty() {
               return Verdict::Drop;
            }
            if marked > 0 {
               bulk.set("ids", &remaining.to_json());
               let _ = set_raw_json(payload, &bulk.to_text());
            }
            Verdict::Keep
         },
         _ => Verdict::Keep,
      }
   }

   async fn gateway_event(tag: u32, _payload: &Payload) {
      if Hook::try_from(tag) == Ok(Hook::Ready) {
         read_account();
      }
   }

   fn render(tag: u32, id: Snowflake) -> Option<Rendered> {
      bind(current_user());
      let tag = Hook::try_from(tag).ok()?;
      let options = opts();
      let entry = STATE.with_borrow(|state| {
         state
            .seen
            .get(&id)
            .filter(|entry| !excluded_entry(&options, entry, state.account))
            .cloned()
      })?;
      let colors = colors();
      let retained = entry.deleted_at.is_some() && options.retain_deleted;
      match tag {
         Hook::History => {
            if !options.show_inline_edits || entry.changes.is_empty() {
               return None;
            }
            let color = Some(colors.argb(if retained {
               ColorSlot::DeletedMessage
            } else {
               ColorSlot::EditedMessage
            }));
            if HOST_MARKUP.get() {
               return Some(Rendered {
                  pieces: vec![Piece {
                     text: history_markup(id, &entry, &options),
                     color,
                     icons: Vec::new(),
                  }],
                  tint:   None,
               });
            }
            let guild = entry.guild;
            let (text, missing) = NAMES.with_borrow_mut(|names| {
               // Asked per server, so a user named elsewhere still gets this
               // server's nickname.
               let mut missing = false;
               for mention in history_mentions(&entry) {
                  missing |= names.asked.insert((guild.unwrap_or(0), mention));
               }
               (
                  history_text(id, &entry, &options, &InGuild { names, guild }),
                  missing,
               )
            });
            if missing {
               defer(Hook::Names.into(), id);
            }
            Some(Rendered {
               pieces: vec![Piece {
                  text,
                  color,
                  icons: Vec::new(),
               }],
               tint:   None,
            })
         },
         Hook::Deleted => {
            let at = entry.deleted_at.filter(|_| retained)?;
            // Phoenix colors the author and the text together.
            let tint = options
               .color_deleted_username
               .then(|| colors.argb(ColorSlot::DeletedMessage));
            let text = if options.message_style == MessageStyle::Highlight {
               if options.show_deleted_time {
                  format!("Deleted · {}", options.clock(at))
               } else {
                  "Deleted".to_owned()
               }
            } else {
               String::new()
            };
            if text.is_empty() && tint.is_none() {
               return None;
            }
            Some(Rendered {
               pieces: vec![Piece {
                  text,
                  color: Some(colors.argb(ColorSlot::DeletedHighlight)),
                  icons: Vec::new(),
               }],
               tint,
            })
         },
         Hook::Tag => {
            if !options.show_tag {
               return None;
            }
            let (text, slot) = if retained {
               ("DELETED", ColorSlot::DeletedHighlight)
            } else if !entry.changes.is_empty() && options.show_inline_edits {
               ("EDITED", ColorSlot::EditedHighlight)
            } else {
               return None;
            };
            Some(Rendered {
               pieces: vec![Piece {
                  text:  text.to_owned(),
                  color: Some(colors.argb(slot)),
                  icons: Vec::new(),
               }],
               tint:   None,
            })
         },
         _ => None,
      }
   }

   fn discord_request(
      tag: u32,
      request: DiscordRequest,
      body: &Body,
   ) -> exports::sunbird::plugin::discord_write_handler::RequestVerdict {
      use exports::sunbird::plugin::discord_write_handler::RequestVerdict;
      if Hook::try_from(tag) != Ok(Hook::SendReply) || request.method != Method::Post {
         return RequestVerdict::Keep;
      }
      let Some(json) = body.json() else {
         return RequestVerdict::Keep;
      };
      let Some((_, entry)) = deleted_target(&json) else {
         return RequestVerdict::Keep;
      };
      quote_reply(&json, &entry).map_or(RequestVerdict::Keep, RequestVerdict::Replace)
   }

   async fn discord_rewrite_response(
      tag: u32,
      request: DiscordRequest,
      status: u16,
      body: &Body,
   ) -> Option<Response> {
      ensure_account();
      match Hook::try_from(tag).ok()? {
         Hook::MessagesGet => messages_page(&request, status, body),
         Hook::DeleteConfirm => {
            delete_confirmed(&request, status).await;
            None
         },
         _ => None,
      }
   }

   async fn deferred(tag: u32, id: u64) {
      match Hook::try_from(tag) {
         Ok(Hook::Names) => resolve_names(id).await,
         Ok(Hook::Restore) => restore(id).await,
         Ok(Hook::Refresh) => pages::refresh().await,
         Ok(Hook::SaveRecent) => {
            sleep(RECENT_DELAY_MS).await;
            save_recent();
         },
         _ => {},
      }
   }

   async fn setting_changed(key: OptionsKey, settings: Options) {
      OPTIONS.set(Some(settings.clone()));
      match key {
         OptionsKey::Persist => {
            if settings.persist {
               save();
            } else {
               erase(SAVED);
            }
         },
         OptionsKey::RememberReceived => save_recent(),
         OptionsKey::RetentionDays => {
            save();
            pages::journal_changed();
         },
         OptionsKey::SkipSelf
         | OptionsKey::SkipBots
         | OptionsKey::IgnoreUsers
         | OptionsKey::IgnoreChannels
         | OptionsKey::IgnoreGuilds
         | OptionsKey::OnlySelectedServers
         | OptionsKey::KeepDms => {
            redraw_all();
            pages::journal_changed();
         },
         OptionsKey::MessageStyle
         | OptionsKey::ShowTag
         | OptionsKey::RetainDeleted
         | OptionsKey::ShowInlineEdits
         | OptionsKey::ColorDeletedUsername
         | OptionsKey::ShowDeletedTime
         | OptionsKey::ShowEditTime
         | OptionsKey::ShowSeconds
         | OptionsKey::Use12HourClock => redraw_all(),
         _ => {},
      }
   }

   async fn setting_pressed(key: String) {
      match key.as_str() {
         "journalDeleted" => pages::open_history(Some(false)).await,
         "journalEdited" => pages::open_history(Some(true)).await,
         "checkCapture" => check_capture().await,
         "colors" => pages::open_colors(),
         "chooseServers" => pages::open_servers().await,
         "ignoredList" => pages::open_ignored(),
         "clearEverything" => confirm_clear().await,
         _ => {},
      }
   }

   async fn ui_event(
      tag: u32,
      event: exports::sunbird::plugin::ui_handler::Event,
      _place: sunbird::plugin::types::Place,
   ) {
      pages::event(tag, event).await;
   }

   fn action_visible(tag: u32, message: &Message) -> bool {
      let Some(id) = message.id() else {
         return false;
      };
      let Ok(tag) = Hook::try_from(tag) else {
         return false;
      };
      ensure_account();
      let options = opts();
      if matches!(tag, Hook::IgnoreUser | Hook::UnignoreUser) {
         let author = message.author().and_then(|author| author.id());
         let me = STATE.with_borrow(|state| state.account);
         return author.is_some_and(|author| {
            Some(author) != me && ignored_target(Some(author)) == (tag == Hook::UnignoreUser)
         });
      }
      STATE.with_borrow(|state| {
         let Some(entry) = state
            .seen
            .get(&id)
            .filter(|entry| !excluded_entry(&options, entry, state.account))
         else {
            return false;
         };
         let edits = !entry.changes.is_empty();
         let deleted = entry.deleted_at.is_some();
         match tag {
            Hook::ViewHistory | Hook::CompareEdits | Hook::RemoveEdits => edits,
            Hook::ViewLogged => deleted && !edits,
            Hook::RemoveLogged => deleted,
            _ => false,
         }
      })
   }

   async fn message_action(tag: u32, _child: Option<u32>, message: &Message) {
      let Some(id) = message.id() else {
         return;
      };
      match Hook::try_from(tag) {
         Ok(Hook::ViewHistory | Hook::ViewLogged) => show_details(id, None).await,
         Ok(Hook::CompareEdits) => pages::open_diff(id),
         Ok(Hook::RemoveEdits) => remove(id, true),
         Ok(Hook::RemoveLogged) => remove(id, false),
         Ok(Hook::IgnoreUser) => {
            if let Some(author) = message.author()
               && let Some(user) = author.id()
            {
               let name = author.username().unwrap_or_else(|| "this user".to_owned());
               ignore(Target {
                  id:    user,
                  scope: "user".to_owned(),
                  name:  name.clone(),
               });
               toast(&format!("Ignoring {name} in logger"));
            }
         },
         Ok(Hook::UnignoreUser) => {
            if let Some(user) = message.author().and_then(|author| author.id()) {
               unignore(user);
               toast("Stopped ignoring this user in logger");
            }
         },
         _ => {},
      }
   }
}

fn update(payload: &Payload) -> exports::sunbird::plugin::rewrite_handler::Verdict {
   use exports::sunbird::plugin::rewrite_handler::Verdict;
   let Some(message) = payload.message() else {
      return Verdict::Keep;
   };
   let (Some(id), Some(channel), Some(content)) =
      (message.id(), message.channel(), message.content())
   else {
      return Verdict::Keep;
   };
   let options = opts();
   if ignored(&options, &message) || !watched(&options, Some(channel)) {
      return Verdict::Keep;
   }
   let author = message.author().and_then(|author| author.id());
   let Some((old, author)) = STATE.with_borrow(|state| {
      let old = state.seen.get(&id);
      let author = author.or_else(|| old.and_then(|entry| entry.author));
      (!own(&options, author, state.account)).then(|| (old.cloned(), author))
   }) else {
      return Verdict::Keep;
   };
   if old
      .as_ref()
      .is_some_and(|entry| excluded(&options, entry.author, entry.channel, entry.guild, entry.bot))
   {
      return Verdict::Keep;
   }
   let at = now();
   let mut removed = Vec::new();
   if let Some(old) = &old {
      let kept = message
         .attachments()
         .iter()
         .filter_map(|attachment| attachment.id())
         .collect::<HashSet<_>>();
      for attachment in &old.attachments {
         if !kept.contains(&attachment.id) {
            removed.push(attachment.clone());
         }
      }
   }
   let mut changes = old
      .as_ref()
      .map(|entry| entry.changes.clone())
      .unwrap_or_default();
   let known = changes.len();
   if options.log_edits
      && let Some(old) = &old
      && old.content != content
   {
      changes.push(Change {
         text: old.content.clone(),
         removed: false,
         at,
      });
   }
   if options.log_edits && !removed.is_empty() && options.keep_attachments {
      let original = old
         .as_ref()
         .and_then(|entry| entry.message.as_deref())
         .and_then(Value::parse)
         .and_then(|value| value.get("attachments"))
         .map(|value| value.items())
         .unwrap_or_default();
      let value = payload.json();
      let mut attachments = value
         .get("attachments")
         .map(|value| value.items())
         .unwrap_or_default();
      attachments.extend(original.into_iter().filter(|attachment| {
         attachment
            .get("id")
            .and_then(|id| id.unsigned())
            .is_some_and(|id| removed.iter().any(|gone| gone.id == id))
      }));
      value.set("attachments", &attachments.to_json());
      let _ = set_raw_json(payload, &value.to_text());
      changes.push(Change {
         text: removed
            .iter()
            .map(|attachment| attachment.filename.clone())
            .collect::<Vec<_>>()
            .join(", "),
         removed: true,
         at,
      });
   }
   let changed = changes.len() != known;
   if changes.len() > CHANGES_LIMIT {
      changes.drain(..changes.len() - CHANGES_LIMIT);
   }
   let limit = options.limit();
   STATE.with_borrow_mut(|state| {
      let entry = state.slot(id, limit);
      entry.content = content;
      entry.attachments = attachments_of(&message);
      entry.channel = Some(channel);
      entry.guild = message.guild().or(entry.guild);
      entry.author = author;
      if let Some(author) = message.author() {
         entry.bot = Some(entry.bot.unwrap_or(false) || author.bot());
      }
      entry.message = slim_json(&message, entry.message.as_deref());
      entry.changes = changes;
   });
   if old.is_some() {
      redraw(id);
   }
   if changed {
      save();
      pages::journal_changed();
   }
   Verdict::Keep
}

/// A page of a channel's messages: learns them, logs what was edited or
/// deleted while away, fills replies to deleted messages and puts the kept
/// deleted messages back in place.
fn messages_page(request: &DiscordRequest, status: u16, body: &Body) -> Option<Response> {
   if !(200..300).contains(&status) {
      return None;
   }
   let text = body.text()?;
   let list = Value::parse(&text)?;
   if list.kind() != sunbird::plugin::json::Kind::Array {
      return None;
   }
   let channel_id = request.channel.or_else(|| {
      request
         .path
         .split('?')
         .next()
         .and_then(|path| path.split('/').nth(2))
         .and_then(|text| text.parse::<u64>().ok())
   })?;
   STATE.with_borrow_mut(|state| state.loaded.insert(channel_id));
   let options = opts();
   let mut refreshed = false;
   for message in body.messages() {
      if !ignored(&options, &message) {
         refreshed |= remember(&message);
      }
   }
   let page = list.items();
   if page.iter().any(|item| {
      item.get("id").and_then(|id| id.unsigned()).is_none()
         || item.get("content").and_then(|content| content.text()).is_none()
   }) {
      if refreshed {
         save();
      }
      return None;
   }
   let page_ids = page
      .iter()
      .filter_map(|message| message.get("id").and_then(|id| id.unsigned()))
      .collect::<Vec<_>>();
   refreshed |= missed_deletions(channel_id, &page_ids, &request.query);
   if refreshed {
      save();
      pages::journal_changed();
   }
   let mut filled = false;
   if options.fill_deleted_replies {
      for message in &page {
         filled |= fill_reply(message);
      }
   }
   let kept = deleted_in(channel_id, &page_ids, &request.query);
   if kept.is_empty() && !filled {
      return None;
   }
   let mut merged = page;
   merged.extend(kept);
   merged.sort_by(newest_first);
   Some(Response {
      status,
      body: merged.to_json(),
   })
}

async fn delete_confirmed(request: &DiscordRequest, status: u16) {
   let options = opts();
   if !options.log_deletes {
      return;
   }
   let path = request.path.split('?').next().unwrap_or("");
   let parts = path.split('/').collect::<Vec<_>>();
   if parts.len() != 5 || parts.get(3) != Some(&"messages") {
      return;
   }
   let (Some(channel_id), Some(message_id)) = (
      parts.get(2).and_then(|text| text.parse::<u64>().ok()),
      parts.get(4).and_then(|text| text.parse::<u64>().ok()),
   ) else {
      return;
   };
   if !(200..300).contains(&status) {
      // The optimistic delete hook kept the row. A refused delete did not
      // happen, so take the mark back unless the server says the message is gone.
      if status != 404 {
         unmark_deleted(message_id);
      }
      return;
   }
   let Some(message) = STATE.with_borrow(|state| state.seen.get(&message_id).cloned()) else {
      return;
   };
   if message.channel != Some(channel_id) || message.message.is_none() {
      return;
   }
   // The optimistic delete hook already kept the row in place.
   let kept = message.deleted_at.is_some();
   let guild = if message.guild.is_none() {
      let account = STATE.with_borrow(|state| state.account);
      let guild = channel_guild(channel_id).await.unwrap_or(message.guild);
      read_account();
      if !STATE.with_borrow(|state| state.account == account) {
         return;
      }
      guild
   } else {
      message.guild
   };
   if !opts().log_deletes || !mark_deleted(message_id, Some(channel_id), guild) {
      return;
   }
   save();
   if kept || !opts().retain_deleted {
      return;
   }
   // Phoenix drops the message when it reads this 204, after the handler
   // returns, so the copy goes back once it has.
   defer(Hook::Restore.into(), message_id);
}

async fn restore(id: u64) {
   sleep(RESTORE_DELAY_MS).await;
   let options = opts();
   if !options.log_deletes || !options.retain_deleted {
      return;
   }
   let Some(restored) = STATE
      .with_borrow(|state| {
         let entry = state.seen.get(&id).filter(|entry| entry.deleted_at.is_some())?;
         (!excluded_entry(&options, entry, state.account))
            .then(|| entry.message.clone())
            .flatten()
      })
      .and_then(|message| Value::parse(&message))
   else {
      return;
   };
   restored.set("nonce", "null");
   if enqueue(Event::MessageCreate.name(), &restored.to_text()).is_err() {
      write(Level::Warn, "Could not restore a deleted message");
   }
}

fn history_mentions(entry: &Entry) -> HashSet<markup::Mention> {
   entry
      .changes
      .iter()
      .filter(|change| !change.removed)
      .flat_map(|change| markup::mentions(&change.text))
      .collect()
}

fn cell_text(cell: Option<&Cell>) -> Option<String> {
   match cell? {
      Cell::Text(text) => Some(text.clone()),
      Cell::Blob(bytes) => String::from_utf8(bytes.clone()).ok(),
      _ => None,
   }
   .filter(|text| !text.is_empty())
}

async fn rows(query: String, args: Vec<String>) -> Vec<Vec<Cell>> {
   match sql(query, args).await {
      Ok(rows) => rows.rows,
      Err(err) => {
         write(Level::Warn, &format!("reading names: {err:?}"));
         Vec::new()
      },
   }
}

/// The users a saved copy of the message carries: its author and whom it
/// mentions.
fn names_in(snapshot: &Value, found: &mut Names) {
   let mut users = snapshot
      .get("mentions")
      .map(|mentions| mentions.items())
      .unwrap_or_default();
   users.extend(snapshot.get("author"));
   for user in users {
      let Some(id) = user.get("id").and_then(|id| id.unsigned()) else {
         continue;
      };
      let name = |key: &str| {
         user
            .get(key)
            .and_then(|value| value.text())
            .filter(|text| !text.is_empty())
      };
      if let Some(name) = name("global_name").or_else(|| name("username")) {
         found.users.insert(id, name);
      }
   }
}

/// Channels Phoenix keeps no row for, like threads, asked of Discord at most
/// this many per message.
const CHANNEL_REQUESTS: usize = 3;

/// The name of channel `channel` from Phoenix's cache, or Discord when asked.
async fn channel_name(channel: u64, ask: bool) -> Option<String> {
   let query = "SELECT json_extract(CAST(v AS TEXT), '$.name') FROM channels WHERE k LIKE ? LIMIT 1";
   let cached = rows(query.to_owned(), vec![format!("%:{channel:020}")])
      .await
      .first()
      .and_then(|row| cell_text(row.first()));
   if cached.is_some() || !ask {
      return cached;
   }
   sunbird::plugin::discord::get(format!("/channels/{channel}"))
      .await
      .ok()
      .filter(|response| response.status == 200)
      .and_then(|response| Value::parse(&response.body))
      .and_then(|value| value.get("name")?.text())
      .filter(|name| !name.is_empty())
}

/// Every server in Phoenix's cache, by name.
async fn servers() -> Vec<(u64, String)> {
   let query = "SELECT k, json_extract(CAST(v AS TEXT), '$.name'), \
                json_extract(CAST(v AS TEXT), '$.properties.name') FROM guilds";
   let mut found = rows(query.to_owned(), Vec::new())
      .await
      .iter()
      .filter_map(|row| {
         let id = cell_text(row.first())?.parse::<u64>().ok()?;
         let name = cell_text(row.get(1))
            .or_else(|| cell_text(row.get(2)))
            .unwrap_or_else(|| id.to_string());
         Some((id, name))
      })
      .collect::<Vec<_>>();
   found.sort_by_key(|(_, name)| name.to_lowercase());
   found
}

/// Looks up the names the edit history of message `id` mentions in Phoenix's
/// cache, then draws it again.
async fn resolve_names(id: u64) {
   let Some((guild, channel, mentions, snapshot)) = STATE.with_borrow(|state| {
      let entry = state.seen.get(&id)?;
      Some((
         entry.guild,
         entry.channel,
         history_mentions(entry),
         entry.message.clone(),
      ))
   }) else {
      return;
   };
   // Messages from a channel's history carry no server id.
   let guild = match (guild, channel) {
      (Some(guild), _) => Some(guild),
      (None, Some(channel)) => {
         let guild = channel_guild(channel).await.flatten();
         STATE.with_borrow_mut(|state| {
            if let Some(entry) = state.seen.get_mut(&id) {
               entry.guild = entry.guild.or(guild);
            }
         });
         guild
      },
      (None, None) => None,
   };
   let mut found = Names::default();
   if let Some(snapshot) = snapshot.as_deref().and_then(Value::parse) {
      names_in(&snapshot, &mut found);
   }
   let users = mentions
      .iter()
      .filter_map(|mention| match mention {
         markup::Mention::User(user) => Some(*user),
         _ => None,
      })
      .collect::<Vec<_>>();
   if !users.is_empty() {
      let marks = vec!["?"; users.len()].join(",");
      let query = format!(
         "SELECT k, json_extract(CAST(v AS TEXT), '$.global_name'), json_extract(CAST(v AS TEXT), \
          '$.username') FROM users WHERE k IN ({marks})"
      );
      for row in rows(query, users.iter().map(|user| format!("{user:020}")).collect()).await {
         if let Some(user) = cell_text(row.first()).and_then(|key| key.parse::<u64>().ok())
            && let Some(name) = cell_text(row.get(1)).or_else(|| cell_text(row.get(2)))
         {
            found.users.insert(user, name);
         }
      }
      if let Some(guild) = guild {
         let query = format!(
            "SELECT k, json_extract(CAST(v AS TEXT), '$.nick') FROM members WHERE k IN ({marks})"
         );
         let keys = users
            .iter()
            .map(|user| format!("{guild:020}:{user:020}"))
            .collect();
         for row in rows(query, keys).await {
            if let Some(user) =
               cell_text(row.first()).and_then(|key| key.split_once(':')?.1.parse::<u64>().ok())
               && let Some(nick) = cell_text(row.get(1))
            {
               found.nicks.insert((guild, user), nick);
            }
         }
      }
   }
   if let Some(guild) = guild
      && mentions
         .iter()
         .any(|mention| matches!(mention, markup::Mention::Role(_)))
   {
      let query = "SELECT json_extract(CAST(v AS TEXT), '$.roles') FROM guilds WHERE k = ? LIMIT 1";
      let roles = rows(query.to_owned(), vec![format!("{guild:020}")])
         .await
         .first()
         .and_then(|row| cell_text(row.first()))
         .and_then(|text| Value::parse(&text));
      // Phoenix keeps a server's roles as a list or by id.
      let roles = roles.map_or_else(Vec::new, |roles| match roles.kind() {
         sunbird::plugin::json::Kind::Object => {
            roles.entries().into_iter().map(|(_, role)| role).collect()
         },
         _ => roles.items(),
      });
      for role in roles {
         if let Some(role_id) = role.get("id").and_then(|id| id.unsigned())
            && let Some(name) = role.get("name").and_then(|name| name.text())
         {
            found.roles.insert(role_id, name);
         }
      }
   }
   let mut requests = 0;
   for mention in &mentions {
      let markup::Mention::Channel(channel) = *mention else {
         continue;
      };
      let ask = requests < CHANNEL_REQUESTS;
      if ask {
         requests += 1;
      }
      if let Some(name) = channel_name(channel, ask).await {
         found.channels.insert(channel, name);
      }
   }
   NAMES.with_borrow_mut(|names| {
      if names.len() + found.len() > NAMES_LIMIT {
         *names = Names::default();
      }
      names.users.extend(found.users);
      names.nicks.extend(found.nicks);
      names.channels.extend(found.channels);
      names.roles.extend(found.roles);
   });
   HISTORY.with_borrow(|decorator| {
      if let Some(decorator) = decorator.as_ref() {
         decorator.invalidate(Some(id));
      }
   });
}

/// A titled group of the settings, like Valenced's `TableRowGroup`.
fn heading(title: &str, specs: Vec<Spec>) -> Group {
   Group {
      title: title.to_owned(),
      description: None,
      specs,
   }
}

fn switch(key: &str, title: &str, description: Option<&str>, default: bool) -> Spec {
   Spec {
      key:         key.to_owned(),
      title:       title.to_owned(),
      description: description.map(str::to_owned),
      kind:        Kind::Switch(SwitchSpec {
         default,
         holds: None,
      }),
   }
}

fn button(key: &str, title: &str, description: Option<&str>, icon: &str) -> Spec {
   Spec {
      key:         key.to_owned(),
      title:       title.to_owned(),
      description: description.map(str::to_owned),
      kind:        Kind::Button(Some(Icon::Mana(icon.to_owned()))),
   }
}

fn select(key: &str, title: &str, description: &str, options: Vec<SettingChoice>, default: &str) -> Spec {
   Spec {
      key:         key.to_owned(),
      title:       title.to_owned(),
      description: Some(description.to_owned()),
      kind:        Kind::Select(Select {
         options,
         default: default.to_owned(),
      }),
   }
}

fn text(key: &str, title: &str, description: &str) -> Spec {
   Spec {
      key:         key.to_owned(),
      title:       title.to_owned(),
      description: Some(description.to_owned()),
      kind:        Kind::Text(String::new()),
   }
}

/// Valenced's settings page, top to bottom: Journal, Capture, style, In chat,
/// Filters, Local storage.
fn define_settings() {
   sunbird::plugin::settings::define_groups(&[
      heading("Journal", vec![
         button(
            "journalDeleted",
            "Deleted messages",
            Some("Open the journal of deleted messages"),
            "Trash",
         ),
         button(
            "journalEdited",
            "Edited messages",
            Some("Open the journal of edited messages"),
            "Transcript",
         ),
      ]),
      heading("Capture", vec![
         switch("logDeletes", "Log deletions", None, true),
         switch("logEdits", "Log edits", None, true),
         switch("skipBots", "Skip bots", None, true),
         switch("skipSelf", "Skip my messages", None, true),
         button(
            "checkCapture",
            "Check message capture",
            Some("How many messages this session received and cached"),
            "Synchronize",
         ),
         select(
            "captureMode",
            "Capture mode",
            "All: watch every message event Discord receives. Loaded: watch the open chat and \
             chats with loaded messages.",
            CaptureMode::choices(),
            "all",
         ),
         Spec {
            key:         "cacheLimit".to_owned(),
            title:       "Maximum cached messages".to_owned(),
            description: Some("100–200000 messages. Default: 20000.".to_owned()),
            kind:        Kind::Number(20000.0),
         },
         select(
            "messageStyle",
            "Deleted and edited messages",
            "Highlight: colored text and a note under the message. Box: colored text without the \
             note. Text only: only the colored text.",
            MessageStyle::choices(),
            "highlight",
         ),
         select(
            "quoteAuthorAs",
            "Replies to deleted messages",
            "@mention: the quote mentions the author, who gets pinged unless you turn the reply's \
             mention off. @name: the author's name as plain text, nobody is pinged.",
            QuoteAuthorAs::choices(),
            "mention",
         ),
      ]),
      heading("In chat", vec![
         switch(
            "showTag",
            "Show a tag next to the name",
            Some("DELETED or EDITED next to the message time"),
            false,
         ),
         switch("retainDeleted", "Keep deleted messages visible", None, true),
         switch("fillDeletedReplies", "Show deleted messages in replies", None, true),
         switch("showInlineEdits", "Show previous versions in chat", None, true),
         switch(
            "colorDeletedUsername",
            "Color deleted usernames",
            Some("Phoenix colors the name and the text of a deleted message together"),
            true,
         ),
         switch(
            "keepAttachments",
            "Keep removed attachments",
            Some("Leave attachments an edit took off the message in place"),
            true,
         ),
         switch("showDeletedTime", "Show deletion time", None, false),
         switch("showEditTime", "Show edit time", None, false),
         switch("showSeconds", "Show seconds in times", None, false),
         switch("use12HourClock", "Use a 12-hour clock", None, false),
         button(
            "colors",
            "Colors",
            Some("Deleted and edited message, username and highlight colors"),
            "PaintbrushThick",
         ),
      ]),
      heading("Filters", vec![
         switch("onlySelectedServers", "Ignore all servers except…", None, false),
         button(
            "chooseServers",
            "Choose servers to log",
            Some("Used while Ignore all servers except… is on"),
            "Filter",
         ),
         switch("keepDMs", "Log DMs and group DMs", None, true),
         button(
            "ignoredList",
            "Ignored users, DMs and channels",
            Some("Tap an item to stop ignoring it"),
            "UserWarning",
         ),
         text(
            "ignoreUsers",
            "Other ignored user IDs",
            "User IDs separated by commas or spaces",
         ),
         text(
            "ignoreChannels",
            "Other ignored channel IDs",
            "Channel IDs separated by commas or spaces",
         ),
         text(
            "ignoreGuilds",
            "Other ignored server IDs",
            "Server IDs separated by commas or spaces",
         ),
      ]),
      heading("Local storage", vec![
         switch("persist", "Save history across restarts", None, true),
         switch(
            "rememberReceived",
            "Remember new messages",
            Some("Messages received before a restart can still be logged when edited or deleted"),
            true,
         ),
         button(
            "clearEverything",
            "Clear everything",
            Some("The history and the cached messages on this device"),
            "Trash",
         ),
         select(
            "retentionDays",
            "History retention",
            "How long logged messages are kept",
            Retention::choices(),
            "7",
         ),

      ]),
   ]);
}
