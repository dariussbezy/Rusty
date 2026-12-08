//! Plugins packed as `.zip`, as Valenced ships them: a `manifest.json` next
//! to the script, or just the script.

use std::io::Read;

use flate2::read::DeflateDecoder;

const LOCAL: u32 = 0x0403_4B50;
const CENTRAL: u32 = 0x0201_4B50;
const END: u32 = 0x0605_4B50;
/// More than any plugin needs, so a crafted archive can't fill memory.
const MAX_ENTRY: usize = 32 << 20;

/// Whether `bytes` start like a zip archive.
pub fn is_zip(bytes: &[u8]) -> bool {
   bytes.starts_with(&LOCAL.to_le_bytes())
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
   bytes
      .get(at..at + 2)
      .map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
   bytes
      .get(at..at + 4)
      .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

struct Entry {
   name:       String,
   method:     u16,
   compressed: usize,
   size:       usize,
   local:      usize,
}

fn entries(bytes: &[u8]) -> Result<Vec<Entry>, String> {
   let bad = || "the .zip is damaged".to_owned();
   // The end record sits in the last 64 KiB plus its own 22 bytes.
   let floor = bytes.len().saturating_sub(22 + 0xFFFF);
   let end = (floor..=bytes.len().saturating_sub(22))
      .rev()
      .find(|&at| u32_at(bytes, at) == Some(END))
      .ok_or_else(bad)?;
   let count = usize::from(u16_at(bytes, end + 10).ok_or_else(bad)?);
   let mut at = u32_at(bytes, end + 16).ok_or_else(bad)? as usize;
   let mut found = Vec::with_capacity(count);
   for _ in 0..count {
      if u32_at(bytes, at) != Some(CENTRAL) {
         return Err(bad());
      }
      let method = u16_at(bytes, at + 10).ok_or_else(bad)?;
      let compressed = u32_at(bytes, at + 20).ok_or_else(bad)? as usize;
      let size = u32_at(bytes, at + 24).ok_or_else(bad)? as usize;
      let name_len = usize::from(u16_at(bytes, at + 28).ok_or_else(bad)?);
      let extra_len = usize::from(u16_at(bytes, at + 30).ok_or_else(bad)?);
      let comment_len = usize::from(u16_at(bytes, at + 32).ok_or_else(bad)?);
      let local = u32_at(bytes, at + 42).ok_or_else(bad)? as usize;
      let name = bytes.get(at + 46..at + 46 + name_len).ok_or_else(bad)?;
      found.push(Entry {
         name: String::from_utf8_lossy(name).replace('\\', "/"),
         method,
         compressed,
         size,
         local,
      });
      at += 46 + name_len + extra_len + comment_len;
   }
   Ok(found)
}

fn read(bytes: &[u8], entry: &Entry) -> Result<Vec<u8>, String> {
   let bad = || format!("{} in the .zip is damaged", entry.name);
   if entry.size > MAX_ENTRY {
      return Err(format!("{} in the .zip is too large", entry.name));
   }
   if u32_at(bytes, entry.local) != Some(LOCAL) {
      return Err(bad());
   }
   let name_len = usize::from(u16_at(bytes, entry.local + 26).ok_or_else(bad)?);
   let extra_len = usize::from(u16_at(bytes, entry.local + 28).ok_or_else(bad)?);
   let start = entry.local + 30 + name_len + extra_len;
   let data = bytes
      .get(start..start + entry.compressed)
      .ok_or_else(bad)?;
   match entry.method {
      0 => Ok(data.to_vec()),
      8 => {
         let mut out = Vec::with_capacity(entry.size);
         DeflateDecoder::new(data)
            .take(MAX_ENTRY as u64 + 1)
            .read_to_end(&mut out)
            .map_err(|_| bad())?;
         if out.len() > MAX_ENTRY {
            return Err(format!("{} in the .zip is too large", entry.name));
         }
         Ok(out)
      },
      other => Err(format!("{} uses zip method {other}, which isn't supported", entry.name)),
   }
}

/// The plugin a `.zip` holds: its name, if its manifest gives one, and the
/// script or wasm component it runs.
pub struct Unpacked {
   pub name:   Option<String>,
   pub file:   String,
   pub script: Vec<u8>,
}

fn is_plugin_file(name: &str) -> bool {
   let lower = name.to_ascii_lowercase();
   (lower.ends_with(".js") || lower.ends_with(".wasm"))
      && !lower.starts_with("__macosx/")
      && !lower.rsplit('/').next().is_some_and(|file| file.starts_with('.'))
}

/// Finds the plugin in `bytes`: the manifest's `dist.script`, else an
/// `index`, `plugin` or `main` script, else the archive's only script.
pub fn unpack(bytes: &[u8]) -> Result<Unpacked, String> {
   let entries = entries(bytes)?;
   let manifest = entries
      .iter()
      .filter(|entry| entry.name.rsplit('/').next() == Some("manifest.json"))
      .min_by_key(|entry| entry.name.len())
      .and_then(|entry| read(bytes, entry).ok())
      .and_then(|raw| serde_json::from_slice::<serde_json::Value>(&raw).ok());
   let wanted = manifest
      .as_ref()
      .and_then(|manifest| manifest.pointer("/dist/script"))
      .and_then(serde_json::Value::as_str)
      .map(|script| script.trim_start_matches("./").to_owned());
   let scripts = entries
      .iter()
      .filter(|entry| is_plugin_file(&entry.name))
      .collect::<Vec<_>>();
   let pick = wanted
      .and_then(|wanted| {
         scripts
            .iter()
            .find(|entry| entry.name == wanted || entry.name.ends_with(&format!("/{wanted}")))
      })
      .or_else(|| {
         scripts.iter().find(|entry| {
            let file = entry.name.rsplit('/').next().unwrap_or_default();
            let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
            ["index", "plugin", "main"].contains(&stem.to_ascii_lowercase().as_str())
         })
      })
      .or_else(|| (scripts.len() == 1).then(|| &scripts[0]))
      .ok_or("the .zip holds no .js or .wasm plugin")?;
   let name = manifest.as_ref().and_then(|manifest| {
      ["/name", "/id"]
         .iter()
         .find_map(|key| manifest.pointer(key).and_then(serde_json::Value::as_str))
         .map(kebab)
         .filter(|name| !name.is_empty())
   });
   Ok(Unpacked {
      name,
      file: pick.name.clone(),
      script: read(bytes, pick)?,
   })
}

/// `Adv. Message Logger` as `adv-message-logger`.
fn kebab(name: &str) -> String {
   let mut out = String::new();
   for word in name
      .split(|c: char| !c.is_ascii_alphanumeric())
      .filter(|word| !word.is_empty())
   {
      if !out.is_empty() {
         out.push('-');
      }
      out.push_str(&word.to_ascii_lowercase());
   }
   out
}
