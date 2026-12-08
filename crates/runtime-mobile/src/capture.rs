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
      .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |left| left.checked_sub(1))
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

#[must_use]
pub fn count() -> usize {
   read().lines().count()
}

pub fn clear() {
   FOLLOW.store(0, Ordering::Relaxed);
   if let Some(path) = path()
      && let Err(err) = std::fs::remove_file(&path)
      && err.kind() != std::io::ErrorKind::NotFound
   {
      log::warn!("capture {}: {err}", path.display());
   }
}
