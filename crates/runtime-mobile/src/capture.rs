//! Records the UI-op batches in which Discord draws its own toasts, dialogs
//! and sheets, so Rusty can build its own from their exact native layouts.
//! Off by default, and only while the user turns it on in Rusty's page.

use std::{
   fs::OpenOptions,
   io::Write,
   path::PathBuf,
   sync::atomic::{
      AtomicBool,
      Ordering,
   },
};

use phoenix_ui_mobile::{
   Op,
   ViewKind,
};

static ON: AtomicBool = AtomicBool::new(false);
const FILE: &str = "captures.jsonl";
/// A few dozen batches fit; past this, nothing more is recorded.
const LIMIT: u64 = 4 << 20;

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
   if !overlay {
      return;
   }
   let Some(path) = path() else {
      return;
   };
   if std::fs::metadata(&path).is_ok_and(|meta| meta.len() > LIMIT) {
      return;
   }
   let Ok(line) = serde_json::to_string(ops) else {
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
   if let Some(path) = path()
      && let Err(err) = std::fs::remove_file(&path)
      && err.kind() != std::io::ErrorKind::NotFound
   {
      log::warn!("capture {}: {err}", path.display());
   }
}
