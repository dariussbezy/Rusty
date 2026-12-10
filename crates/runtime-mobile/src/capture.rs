//! Records the UI-op batches in which Discord draws its own screens, toasts,
//! dialogs and sheets, so Rusty can build its own from their exact native
//! layouts. Off by default, and only while the user turns it on in Rusty's
//! page. A copy hands the recording out compressed, in clipboard-sized parts.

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

/// Saves `ops` as one JSON line when it draws anything new: a screen, or an
/// overlay and the batches after it that animate and dismiss it.
pub fn record(ops: &[Op]) {
   if !enabled() {
      return;
   }
   let creates = ops.iter().any(|op| matches!(op, Op::Create { .. }));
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
   } else if creates {
      // A screen or a view on one, kept without the batches after it.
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

/// The next clipboard-sized part of the captures, as `(part, parts, text)`:
/// the whole recording deflated and in base64, cut in parts that each say
/// which they are. Starts over after the last one.
#[must_use]
pub fn next_part() -> Option<(usize, usize, String)> {
   use base64::Engine as _;
   use flate2::{
      Compression,
      write::DeflateEncoder,
   };
   let all = read();
   if all.is_empty() {
      return None;
   }
   let mut encoder = DeflateEncoder::new(Vec::new(), Compression::best());
   encoder.write_all(all.as_bytes()).ok()?;
   let packed = base64::engine::general_purpose::STANDARD.encode(encoder.finish().ok()?);
   let chunks = packed.as_bytes().chunks(PART).collect::<Vec<_>>();
   let count = chunks.len();
   let mut parts = chunks
      .iter()
      .enumerate()
      .map(|(at, chunk)| {
         format!(
            "rusty-capture {}/{count}\n{}\n",
            at + 1,
            String::from_utf8_lossy(chunk)
         )
      })
      .collect::<Vec<_>>();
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
