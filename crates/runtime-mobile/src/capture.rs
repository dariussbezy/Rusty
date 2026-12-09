//! Records the UI-op batches in which Discord draws its own toasts, dialogs
//! and sheets, so Rusty can build its own from their exact native layouts.
//! Off by default, and only while the user turns it on in Rusty's page.

use std::{
   fs::OpenOptions,
   io::Write,
   path::PathBuf,
   sync::atomic::{
      AtomicBool,
      AtomicU32,
      Ordering,
   },
};

use phoenix_ui_mobile::{
   Op,
   ViewKind,
};

static ON: AtomicBool = AtomicBool::new(false);
/// Batches still to record after an overlay opened, so its enter and exit
/// motion and its dismissal are kept too.
static FOLLOW: AtomicU32 = AtomicU32::new(0);
const AFTER: u32 = 40;
const FILE: &str = "captures.jsonl";
/// The most one copy puts on the clipboard. Android's clipboard goes through
/// a binder transaction, which fails past about 1 MB and takes Discord down.
const PART: usize = 200 << 10;
/// The next part [`next_part`] hands out.
static NEXT_PART: AtomicU32 = AtomicU32::new(0);
/// Past this, nothing more is recorded.
const LIMIT: u64 = 16 << 20;

#[must_use]
pub fn enabled() -> bool {
   ON.load(Ordering::Relaxed)
}

pub fn set_enabled(on: bool) {
   ON.store(on, Ordering::Relaxed);
}

fn path() -> Option<PathBuf> {
   phoenix_runtime::state().map(|state| state.home.join(FILE))
}

/// Saves `ops` as one JSON line when it creates an overlay.
pub fn record(ops: &[Op]) {
   if !enabled() {
      return;
   }
   let overlay = ops.iter().any(|op| {
      matches!(
         op,
         Op::Create {
            kind: ViewKind::Modal
               | ViewKind::Banner
               | ViewKind::Sheet
               | ViewKind::Popover
               | ViewKind::SystemOverlay,
            ..
         }
      )
   });
   if overlay {
      FOLLOW.store(AFTER, Ordering::Relaxed);
   } else if FOLLOW
      .try_update(Ordering::Relaxed, Ordering::Relaxed, |left| left.checked_sub(1))
      .is_err()
   {
      return;
   }
   let Some(path) = path() else {
      return;
   };
   if std::fs::metadata(&path).is_ok_and(|meta| meta.len() > LIMIT) {
      return;
   }
   phoenix_ui_mobile::inspect::FULL.store(true, Ordering::Relaxed);
   let line = serde_json::to_string(ops);
   phoenix_ui_mobile::inspect::FULL.store(false, Ordering::Relaxed);
   let Ok(line) = line else {
      return;
   };
   match OpenOptions::new().create(true).append(true).open(&path) {
      Ok(mut file) => {
         if let Err(err) = writeln!(file, "{line}") {
            log::warn!("capture: {err}");
         }
      },
      Err(err) => log::warn!("capture {}: {err}", path.display()),
   }
}

/// Every recorded batch, one JSON array per line.
#[must_use]
pub fn read() -> String {
   path()
      .and_then(|path| std::fs::read_to_string(path).ok())
      .unwrap_or_default()
}

/// The next clipboard-sized part of the captures, whole lines only, as
/// `(part, parts, text)`. Starts over after the last one.
#[must_use]
pub fn next_part() -> Option<(usize, usize, String)> {
   let all = read();
   let mut parts: Vec<String> = Vec::new();
   for line in all.lines() {
      match parts.last_mut() {
         Some(part) if part.len() + line.len() < PART => {
            part.push_str(line);
            part.push('\n');
         },
         _ => parts.push(format!("{line}\n")),
      }
   }
   if parts.is_empty() {
      return None;
   }
   let count = parts.len();
   let at = usize::try_from(NEXT_PART.load(Ordering::Relaxed)).unwrap_or(0) % count;
   NEXT_PART.store(u32::try_from((at + 1) % count).unwrap_or(0), Ordering::Relaxed);
   Some((at + 1, count, parts.swap_remove(at)))
}

#[must_use]
pub fn count() -> usize {
   read().lines().count()
}

pub fn clear() {
   FOLLOW.store(0, Ordering::Relaxed);
   NEXT_PART.store(0, Ordering::Relaxed);
   if let Some(path) = path()
      && let Err(err) = std::fs::remove_file(&path)
      && err.kind() != std::io::ErrorKind::NotFound
   {
      log::warn!("capture {}: {err}", path.display());
   }
}
