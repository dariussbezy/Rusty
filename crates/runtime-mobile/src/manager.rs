//! Rusty Manager installs and updates Rusty on Android: it patches Discord
//! with the newest loader and hands the APK to Android's installer. The app
//! itself only says when an update is out and opens the manager, or the
//! manager's release page when it is not installed.

use std::{
   ffi::CStr,
   fs,
   path::Path,
   sync::OnceLock,
};

/// Rusty Manager's package.
pub const PACKAGE: &str = "dev.dariussbezy.rusty.manager";
/// Where Rusty Manager is downloaded from.
pub const RELEASES: &str = "https://github.com/dariussbezy/rusty-manager/releases/latest";
/// What the update banner says to do.
pub const HINT: &str = "update it in Rusty Manager";

/// Opens Rusty Manager, or its release page when it is not installed.
pub fn open() {
   if let Err(err) = crate::install::launch(PACKAGE) {
      log::info!("Rusty Manager: {err}, opening its releases");
      if let Err(err) = crate::picker::open(RELEASES) {
         log::warn!("open {RELEASES}: {err}");
      }
   }
}

/// Deletes updates older builds left for Android's installer, since each is
/// as big as the app.
pub fn forget_update(files: &Path) {
   let real = crate::install::files_dir().filter(|real| real != files);
   for dir in [Some(files), real.as_deref()].into_iter().flatten() {
      for name in ["phoenix-update.apk", "discord-update.apk"] {
         let _ = fs::remove_file(dir.join(name));
      }
   }
}

/// Whether the installed APK is signed with Rusty's key, as the manager and
/// the site sign it.
pub fn rusty_signed() -> bool {
   static SIGNED: OnceLock<bool> = OnceLock::new();
   *SIGNED.get_or_init(|| {
      let signed = crate::host::base_apk()
         .map_err(|err| err.to_string())
         .and_then(|base| {
            let map = crate::host::Map::open(&base).map_err(|err| format!("{base}: {err}"))?;
            patcher::signed_by_sunbird(map.bytes()).map_err(|err| err.to_string())
         });
      signed.unwrap_or_else(|err| {
         log::warn!("reading the APK's signer: {err}");
         true
      })
   })
}

/// The running Discord's version name and code.
pub fn discord_version() -> Option<String> {
   let base = crate::host::base_apk().ok()?;
   let map = crate::host::Map::open(&base).ok()?;
   let info = patcher::manifest_info(map.bytes()).ok()?;
   Some(format!("{} ({})", info.version_name, info.version_code))
}

/// An Android system property, like `ro.product.model`.
pub fn property(name: &CStr) -> Option<String> {
   let mut value = [0u8; libc::PROP_VALUE_MAX as usize];
   // SAFETY: `value` holds PROP_VALUE_MAX bytes, the most the call writes,
   // NUL included.
   let len = unsafe { libc::__system_property_get(name.as_ptr(), value.as_mut_ptr().cast()) };
   if len <= 0 {
      return None;
   }
   CStr::from_bytes_until_nul(&value)
      .ok()?
      .to_str()
      .ok()
      .map(str::to_owned)
}
