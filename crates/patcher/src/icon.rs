//! Rusty's launcher icon. Discord's adaptive app icons keep its white glyph
//! over Rusty's red, and its bitmap app icons, which older launchers draw,
//! become Rusty's.

use crate::{
   Error,
   manifest,
};

/// The red behind the glyph, as ARGB.
pub const RED: u32 = 0xFFDD_432E;

/// Rusty's bitmap icons, by width in pixels.
const SQUARE: [(u32, &[u8]); 3] = [
   (96, include_bytes!("../assets/icon-square-96.png")),
   (144, include_bytes!("../assets/icon-square-144.png")),
   (192, include_bytes!("../assets/icon-square-192.png")),
];
const ROUND: [(u32, &[u8]); 3] = [
   (96, include_bytes!("../assets/icon-round-96.png")),
   (144, include_bytes!("../assets/icon-round-144.png")),
   (192, include_bytes!("../assets/icon-round-192.png")),
];

/// Whether `name` is one of the app's own launcher icons, rather than one of
/// the alternate icons the user can pick or a layer of an adaptive icon.
pub fn wanted(name: &str) -> bool {
   let Some(file) = name
      .strip_prefix("res/mipmap-")
      .and_then(|rest| rest.split_once('/'))
      .map(|(_, file)| file)
   else {
      return false;
   };
   let stem = file.split('.').next().unwrap_or(file);
   (stem.starts_with("ic_logo") || stem.starts_with("ic_launcher"))
      && !["foreground", "background", "monochrome"]
         .iter()
         .any(|layer| stem.contains(layer))
}

/// Rusty's version of icon `name`, whose bytes `data` reads, or `None` to keep
/// Discord's: an adaptive icon gets Rusty's red behind its glyph, and a PNG is
/// swapped for Rusty's own of the nearest size.
pub fn replace(
   name: &str,
   data: impl FnOnce() -> Result<Vec<u8>, Error>,
) -> Result<Option<Vec<u8>>, Error> {
   if !wanted(name) {
      return Ok(None);
   }
   if name.ends_with(".xml") {
      return manifest::recolor_adaptive_icon(&data()?, RED);
   }
   if !name.ends_with(".png") {
      return Ok(None);
   }
   let original = data()?;
   let Some(width) = png_width(&original) else {
      return Ok(None);
   };
   let set = if name.contains("round") { ROUND } else { SQUARE };
   let (_, bytes) = set
      .iter()
      .min_by_key(|(size, _)| size.abs_diff(width))
      .copied()
      .unwrap_or(set[2]);
   Ok(Some(bytes.to_vec()))
}

/// A PNG's width from its header.
fn png_width(png: &[u8]) -> Option<u32> {
   if !png.starts_with(b"\x89PNG\r\n\x1a\n") || png.get(12..16)? != b"IHDR" {
      return None;
   }
   Some(u32::from_be_bytes(png.get(16..20)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn picks_app_icons_only() {
      assert!(wanted("res/mipmap-anydpi-v26/ic_logo_square_canary.xml"));
      assert!(wanted("res/mipmap-xxhdpi-v4/ic_logo_round_canary.png"));
      assert!(wanted("res/mipmap-anydpi-v21/ic_launcher_round.xml"));
      assert!(!wanted("res/mipmap-xxxhdpi-v4/ic_logo_foreground.png"));
      assert!(!wanted("res/mipmap-anydpi-v26/angry.xml"));
      assert!(!wanted("res/drawable/ic_logo.xml"));
   }

   #[test]
   fn swaps_png_by_size() {
      let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
      png.extend(140u32.to_be_bytes());
      let swapped = replace("res/mipmap-xxhdpi-v4/ic_logo_square_canary.png", || Ok(png))
         .unwrap()
         .unwrap();
      assert_eq!(png_width(&swapped), Some(144));
   }
}
