//! Puts iOS's own face, or an imported font, in place of gg sans. Phoenix
//! iOS asks UIKit for gg sans by PostScript name (`ggsans-Normal`,
//! `ggsans-SemiboldItalic`, ...) through `+[UIFont fontWithName:size:]` and
//! `+[UIFontDescriptor fontDescriptorWithName:size:]`. Both are swapped for
//! versions that answer those names with the chosen face and pass every
//! other name through. The swap holds until Discord quits, so a change of
//! font applies after a reload.

use std::{
   ffi::{
      CStr,
      c_char,
      c_void,
   },
   fs,
   mem::transmute,
   path::{
      Path,
      PathBuf,
   },
   ptr,
   sync::OnceLock,
};

use sha2::{
   Digest,
   Sha256,
};

type Id = *mut c_void;
type Sel = *const c_void;
type Imp = *const c_void;
type Method = *mut c_void;

const UTF8: usize = 4;
const MAX_BYTES: usize = 16 << 20;
/// gg sans' PostScript names start with this.
const GG_SANS: &str = "ggsans-";
/// `kCTFontManagerScopeProcess`: the font is Discord's alone, until it quits.
const SCOPE_PROCESS: u32 = 1;

#[link(name = "objc")]
unsafe extern "C" {
   fn objc_getClass(name: *const c_char) -> Id;
   fn object_getClass(object: Id) -> Id;
   fn sel_registerName(name: *const c_char) -> Sel;
   fn class_getClassMethod(class: Id, selector: Sel) -> Method;
   fn method_getImplementation(method: Method) -> Imp;
   fn method_setImplementation(method: Method, imp: Imp) -> Imp;
   fn objc_msgSend();
}

#[link(name = "UIKit", kind = "framework")]
unsafe extern "C" {}

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
   fn CTFontManagerRegisterFontsForURL(url: Id, scope: u32, error: *mut Id) -> bool;
   fn CTFontManagerCreateFontDescriptorsFromURL(url: Id) -> Id;
   fn CTFontDescriptorCopyAttribute(descriptor: Id, attribute: Id) -> Id;
   static kCTFontNameAttribute: Id;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
   fn CFArrayGetCount(array: Id) -> isize;
   fn CFArrayGetValueAtIndex(array: Id, index: isize) -> Id;
   fn CFRelease(object: Id);
}

/// `objc_msgSend` cast to one method's signature, which arm64 requires since
/// it passes no argument count.
macro_rules! send {
   ($receiver:expr, $selector:literal $(, $arg:expr => $kind:ty)* ; $ret:ty) => {{
      // SAFETY: the signature matches the selector's UIKit declaration.
      let send = unsafe {
         transmute::<unsafe extern "C" fn(), unsafe extern "C" fn(Id, Sel $(, $kind)*) -> $ret>(
            objc_msgSend,
         )
      };
      // SAFETY: a NUL-terminated selector name.
      let selector = unsafe { sel_registerName(concat!($selector, "\0").as_ptr().cast()) };
      // SAFETY: the receiver is a live object of a class that has the selector.
      unsafe { send($receiver, selector $(, $arg)*) }
   }};
}

fn class(name: &CStr) -> Id {
   // SAFETY: a NUL-terminated class name.
   unsafe { objc_getClass(name.as_ptr()) }
}

fn string(text: &str) -> Id {
   let allocated = send!(class(c"NSString"), "alloc"; Id);
   let string = send!(
      allocated,
      "initWithBytes:length:encoding:",
      text.as_ptr() => *const u8,
      text.len() => usize,
      UTF8 => usize;
      Id
   );
   send!(string, "autorelease"; Id)
}

fn text(string: Id) -> Option<String> {
   if string.is_null() {
      return None;
   }
   let utf8 = send!(string, "UTF8String"; *const c_char);
   if utf8.is_null() {
      return None;
   }
   // SAFETY: `UTF8String` is NUL-terminated and lives as long as the string.
   Some(unsafe { CStr::from_ptr(utf8) }.to_string_lossy().into_owned())
}

/// What takes gg sans' place.
#[derive(Clone, Copy)]
pub enum Face {
   /// iOS's own face, San Francisco.
   System,
   Imported,
}

/// The chosen face, and for an imported font its PostScript name.
struct Chosen {
   face:     Face,
   imported: Option<String>,
}

static CHOSEN: OnceLock<Chosen> = OnceLock::new();
static FONT_WITH_NAME: OnceLock<usize> = OnceLock::new();
static DESCRIPTOR_WITH_NAME: OnceLock<usize> = OnceLock::new();

type WithName = unsafe extern "C" fn(Id, Sel, Id, f64) -> Id;

/// UIKit's weight for gg sans' `name`, by its suffix after `ggsans-`.
fn weight(name: &str) -> f64 {
   let style = name.trim_start_matches(GG_SANS).trim_end_matches("Italic");
   match style {
      "Medium" => 0.23,
      "Semibold" | "SemiBold" => 0.3,
      "Bold" => 0.4,
      "ExtraBold" => 0.56,
      _ => 0.0,
   }
}

/// The name to ask UIKit for in gg sans' place, or `None` to keep the call.
fn replacement(name: Id) -> Option<(String, &'static Chosen)> {
   let chosen = CHOSEN.get()?;
   let name = text(name)?;
   name.starts_with(GG_SANS).then_some((name, chosen))
}

fn system_font(name: &str, size: f64) -> Id {
   send!(
      class(c"UIFont"),
      "systemFontOfSize:weight:",
      size => f64,
      weight(name) => f64;
      Id
   )
}

unsafe extern "C" fn font_with_name(class: Id, selector: Sel, name: Id, size: f64) -> Id {
   let Some(original) = FONT_WITH_NAME.get() else {
      return ptr::null_mut();
   };
   // SAFETY: the address is the original implementation of this method.
   let original = unsafe { transmute::<usize, WithName>(*original) };
   match replacement(name) {
      Some((gg, Chosen { face: Face::System, .. })) => system_font(&gg, size),
      Some((_, Chosen { imported: Some(imported), .. })) => {
         // SAFETY: the original method, with a name it accepts.
         let font = unsafe { original(class, selector, string(imported), size) };
         // SAFETY: as above, with the name it was asked for.
         if font.is_null() { unsafe { original(class, selector, name, size) } } else { font }
      },
      // SAFETY: as above.
      _ => unsafe { original(class, selector, name, size) },
   }
}

unsafe extern "C" fn descriptor_with_name(class: Id, selector: Sel, name: Id, size: f64) -> Id {
   let Some(original) = DESCRIPTOR_WITH_NAME.get() else {
      return ptr::null_mut();
   };
   // SAFETY: the address is the original implementation of this method.
   let original = unsafe { transmute::<usize, WithName>(*original) };
   match replacement(name) {
      Some((gg, Chosen { face: Face::System, .. })) => {
         let font = system_font(&gg, size);
         if font.is_null() {
            // SAFETY: the original method, with the name it was asked for.
            unsafe { original(class, selector, name, size) }
         } else {
            send!(font, "fontDescriptor"; Id)
         }
      },
      // SAFETY: the original method, with a name it accepts.
      Some((_, Chosen { imported: Some(imported), .. })) => unsafe {
         original(class, selector, string(imported), size)
      },
      // SAFETY: as above, with the name it was asked for.
      _ => unsafe { original(class, selector, name, size) },
   }
}

/// Swaps `selector` of `class_name`'s class side for `replacement`, keeping
/// the original in `slot`.
fn swap(class_name: &CStr, selector: &CStr, replacement: WithName, slot: &OnceLock<usize>) {
   let target = class(class_name);
   if target.is_null() {
      log::warn!("fonts: no {class_name:?}");
      return;
   }
   // SAFETY: a live class; its metaclass holds the class methods.
   let meta = unsafe { object_getClass(target) };
   // SAFETY: a NUL-terminated selector name.
   let selector = unsafe { sel_registerName(selector.as_ptr()) };
   // SAFETY: a live class and a registered selector.
   let method = unsafe { class_getClassMethod(meta, selector) };
   if method.is_null() {
      log::warn!("fonts: no {selector:?} on {class_name:?}");
      return;
   }
   // The original is kept before the swap, so a call that lands right after
   // it finds it.
   // SAFETY: the method exists.
   let original = unsafe { method_getImplementation(method) };
   if original.is_null() || slot.set(original as usize).is_err() {
      return;
   }
   // SAFETY: the method exists, and the replacement has its signature.
   unsafe { method_setImplementation(method, replacement as Imp) };
}

/// Registers the imported font with Discord's process and gives its
/// PostScript name.
fn register(path: &Path) -> Result<String, String> {
   let url = send!(
      class(c"NSURL"),
      "fileURLWithPath:",
      string(&path.to_string_lossy()) => Id;
      Id
   );
   if url.is_null() {
      return Err("The font's path is not a URL".to_owned());
   }
   // SAFETY: a file URL; the error out-parameter may be null.
   let registered = unsafe { CTFontManagerRegisterFontsForURL(url, SCOPE_PROCESS, ptr::null_mut()) };
   // SAFETY: a file URL. The array is owned here and released below.
   let descriptors = unsafe { CTFontManagerCreateFontDescriptorsFromURL(url) };
   if descriptors.is_null() {
      return Err("iOS can't read that font".to_owned());
   }
   // SAFETY: a live CFArray of font descriptors.
   let name = (unsafe { CFArrayGetCount(descriptors) } > 0)
      .then(|| {
         // SAFETY: index 0 of a non-empty array.
         let first = unsafe { CFArrayGetValueAtIndex(descriptors, 0) };
         // SAFETY: a live descriptor and CoreText's name attribute key.
         let name = unsafe { CTFontDescriptorCopyAttribute(first, kCTFontNameAttribute) };
         let text = text(name);
         if !name.is_null() {
            // SAFETY: the copy is owned here.
            unsafe { CFRelease(name) };
         }
         text
      })
      .flatten();
   // SAFETY: created above and owned here.
   unsafe { CFRelease(descriptors) };
   if !registered {
      log::info!("fonts: the font was registered already");
   }
   name.ok_or_else(|| "That font has no PostScript name".to_owned())
}

fn path(owner: &str) -> Result<PathBuf, String> {
   let home = &phoenix_runtime::state()
      .ok_or("Phoenix has not started")?
      .home;
   let file = phoenix_runtime::hex(&Sha256::digest(owner));
   Ok(home.join("fonts").join(format!("{file}.ttf")))
}

/// Puts `face` in gg sans' place for the rest of this run.
pub fn apply(owner: &str, face: Face) -> Result<(), String> {
   let imported = match face {
      Face::System => None,
      Face::Imported => Some(register(&path(owner)?)?),
   };
   if CHOSEN.set(Chosen { face, imported }).is_err() {
      // Swapped already this run: the change applies after a reload.
      return Ok(());
   }
   swap(c"UIFont", c"fontWithName:size:", font_with_name, &FONT_WITH_NAME);
   swap(
      c"UIFontDescriptor",
      c"fontDescriptorWithName:size:",
      descriptor_with_name,
      &DESCRIPTOR_WITH_NAME,
   );
   Ok(())
}

/// Lets the user pick a TTF or OTF and keeps it for [`Face::Imported`].
pub fn import(owner: &str) -> Result<bool, String> {
   let Some((name, bytes)) = crate::picker::pick_file()? else {
      return Ok(false);
   };
   let extension = Path::new(&name)
      .extension()
      .and_then(|value| value.to_str());
   if !extension
      .is_some_and(|kind| kind.eq_ignore_ascii_case("ttf") || kind.eq_ignore_ascii_case("otf"))
      || !matches!(bytes.get(..4), Some(b"\0\x01\0\0" | b"OTTO" | b"true"))
      || bytes.len() > MAX_BYTES
   {
      return Err("Choose a TTF or OTF font of at most 16 MiB".into());
   }
   let path = path(owner)?;
   let directory = path
      .parent()
      .ok_or("The private font directory is unavailable")?;
   fs::create_dir_all(directory).map_err(|err| err.to_string())?;
   fs::write(&path, bytes).map_err(|err| err.to_string())?;
   Ok(true)
}
