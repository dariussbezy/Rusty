//! Emoji packs, like Valenced's: Discord draws Unicode emoji as text in the
//! system's emoji font, and a pack swaps each for its own picture, drawn
//! inline the way Discord draws custom emoji (a `U+FFFC` span holding an
//! image). Packs are the built-in ones below, served by public CDNs, or ones
//! theme plugins register.

use phoenix_ui_mobile::{
   Op,
   Prop,
   ViewKind,
   get_prop,
   prop,
};
use phoenix_wire::Value;

/// How a pack names an emoji's picture from its code points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Naming {
   /// `1f44d-1f3fb`, without U+FE0F unless the emoji has a joiner, as Twemoji
   /// names them.
   Twemoji,
   /// Every code point, U+FE0F included, as emoji-datasource names them.
   Unified,
   /// `emoji_u1f44d_1f3fb`, without U+FE0F, as Noto names them.
   Noto,
   /// `1F44D-1F3FB` in capitals, without U+FE0F, as OpenMoji names them.
   OpenMoji,
}

/// A built-in pack: its id, its name and where its pictures are, with
/// `{}` for the emoji's file name.
pub struct Builtin {
   pub id:     &'static str,
   pub name:   &'static str,
   pub url:    &'static str,
   pub naming: Naming,
}

pub const BUILTIN: [Builtin; 5] = [
   Builtin {
      id:     "twemoji",
      name:   "Twemoji",
      url:    "https://cdn.jsdelivr.net/gh/jdecked/twemoji@15.1.0/assets/72x72/{}.png",
      naming: Naming::Twemoji,
   },
   Builtin {
      id:     "apple",
      name:   "Apple",
      url:    "https://cdn.jsdelivr.net/npm/emoji-datasource-apple@15.1.2/img/apple/64/{}.png",
      naming: Naming::Unified,
   },
   Builtin {
      id:     "google",
      name:   "Google",
      url:    "https://cdn.jsdelivr.net/npm/emoji-datasource-google@15.1.2/img/google/64/{}.png",
      naming: Naming::Unified,
   },
   Builtin {
      id:     "noto",
      name:   "Noto",
      url:    "https://cdn.jsdelivr.net/gh/googlefonts/noto-emoji@v2.047/png/72/{}.png",
      naming: Naming::Noto,
   },
   Builtin {
      id:     "openmoji",
      name:   "OpenMoji",
      url:    "https://cdn.jsdelivr.net/npm/openmoji@15.1.0/color/72x72/{}.png",
      naming: Naming::OpenMoji,
   },
];

/// The pack in use: a URL with `{}` for the file name, and how files are
/// named.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pack {
   pub url:    String,
   pub naming: Naming,
}

impl Pack {
   /// The picture of the emoji made of `chars`.
   fn picture(&self, chars: &[char]) -> String {
      let joined = chars.contains(&'\u{200D}');
      let hex = |upper: bool, sep: &str, keep_fe0f: bool| {
         chars
            .iter()
            .filter(|&&ch| keep_fe0f || ch != '\u{FE0F}')
            .map(|&ch| {
               if upper {
                  format!("{:X}", u32::from(ch))
               } else {
                  format!("{:x}", u32::from(ch))
               }
            })
            .collect::<Vec<_>>()
            .join(sep)
      };
      let file = match self.naming {
         Naming::Twemoji => hex(false, "-", joined),
         Naming::Unified => hex(false, "-", true),
         Naming::Noto => format!("emoji_u{}", hex(false, "_", false)),
         Naming::OpenMoji => hex(true, "-", false),
      };
      self.url.replace("{}", &file)
   }
}

const fn pictographic(ch: char) -> bool {
   matches!(ch as u32,
      0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2300..=0x23FF | 0x2B00..=0x2BFF
      | 0x3030 | 0x303D | 0x3297 | 0x3299 | 0x2190..=0x21FF | 0x2934 | 0x2935
      | 0x25AA..=0x25FE | 0x2122 | 0x2139 | 0x203C | 0x2049 | 0x00A9 | 0x00AE)
}

const fn regional(ch: char) -> bool {
   matches!(ch as u32, 0x1F1E6..=0x1F1FF)
}

const fn modifier(ch: char) -> bool {
   matches!(ch as u32, 0xFE0F | 0x20E3 | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F)
}

/// One run of text: plain, or one emoji's code points.
enum Run {
   Text(String),
   Emoji(Vec<char>),
}

/// `text` split into plain runs and emoji. Symbols that are text by default
/// (like © or ↔) count as emoji only with U+FE0F after them, and a digit,
/// `#` or `*` only as a keycap.
fn runs(text: &str) -> Vec<Run> {
   let chars = text.chars().collect::<Vec<_>>();
   let mut out = Vec::new();
   let mut plain = String::new();
   let mut at = 0;
   while at < chars.len() {
      let ch = chars[at];
      let next = chars.get(at + 1).copied();
      let keycap = (ch.is_ascii_digit() || ch == '#' || ch == '*')
         && (next == Some('\u{20E3}')
            || (next == Some('\u{FE0F}') && chars.get(at + 2) == Some(&'\u{20E3}')));
      let text_default = (ch as u32) < 0x2600 || matches!(ch as u32, 0x2B00..=0x2BFF);
      let starts = keycap
         || regional(ch)
         || (pictographic(ch) && (!text_default || next == Some('\u{FE0F}')));
      if !starts {
         plain.push(ch);
         at += 1;
         continue;
      }
      let mut emoji = vec![ch];
      at += 1;
      if regional(ch) && chars.get(at).copied().is_some_and(regional) {
         emoji.push(chars[at]);
         at += 1;
      }
      loop {
         while let Some(&next) = chars.get(at)
            && modifier(next)
         {
            emoji.push(next);
            at += 1;
         }
         if chars.get(at) == Some(&'\u{200D}')
            && let Some(&joined) = chars.get(at + 1)
            && pictographic(joined)
         {
            emoji.extend([chars[at], joined]);
            at += 2;
            continue;
         }
         break;
      }
      if !plain.is_empty() {
         out.push(Run::Text(std::mem::take(&mut plain)));
      }
      out.push(Run::Emoji(emoji));
   }
   if !plain.is_empty() {
      out.push(Run::Text(plain));
   }
   out
}

fn has_emoji(text: &str) -> bool {
   text.chars().any(|ch| pictographic(ch) || regional(ch))
      && runs(text).iter().any(|run| matches!(run, Run::Emoji(_)))
}

/// A span drawing `emoji` from `pack` at `size`, with `attrs`, the span's
/// other fields.
fn picture_span(pack: &Pack, emoji: &[char], size: f64, attrs: &[(phoenix_wire::Key, Value)]) -> Value {
   let mut fields = attrs.to_vec();
   fields.push((Prop::TEXT.key(), Value::Str("\u{FFFC}".to_owned())));
   fields.push((
      prop!("image").key(),
      Value::Obj(vec![
         (Prop::URI.key(), Value::Str(pack.picture(emoji))),
         (prop!("size").key(), Value::F64(size)),
         (prop!("belowBaseline").key(), Value::F64(size * 0.18)),
      ]),
   ));
   Value::Obj(fields)
}

/// `text` as spans, each emoji a picture, the rest keeping `attrs`.
fn split_span(pack: &Pack, text: &str, size: f64, attrs: &[(phoenix_wire::Key, Value)]) -> Vec<Value> {
   runs(text)
      .into_iter()
      .map(|run| {
         match run {
            Run::Text(plain) => {
               let mut fields = attrs.to_vec();
               fields.push((Prop::TEXT.key(), Value::Str(plain)));
               Value::Obj(fields)
            },
            Run::Emoji(emoji) => picture_span(pack, &emoji, size, attrs),
         }
      })
      .collect()
}

/// Rewrites spans in `spans` that hold emoji. Whether any did.
fn rewrite_spans(pack: &Pack, spans: &mut Vec<Value>, size: f64) -> bool {
   let mut changed = false;
   let mut out = Vec::with_capacity(spans.len());
   for span in spans.drain(..) {
      let Value::Obj(fields) = &span else {
         out.push(span);
         continue;
      };
      // A span already drawing a picture, like a custom emoji, stays.
      let pictured = fields.iter().any(|(key, _)| *key == prop!("image").key());
      let text = fields.iter().find_map(|(key, value)| {
         match value {
            Value::Str(text) if *key == Prop::TEXT.key() => Some(text.clone()),
            _ => None,
         }
      });
      match text {
         Some(text) if !pictured && has_emoji(&text) => {
            let attrs = fields
               .iter()
               .filter(|(key, _)| *key != Prop::TEXT.key())
               .cloned()
               .collect::<Vec<_>>();
            out.extend(split_span(pack, &text, size, &attrs));
            changed = true;
         },
         _ => out.push(span),
      }
   }
   *spans = out;
   changed
}

/// Swaps the emoji in `ops`' text for `pack`'s pictures. Whether anything
/// changed.
pub fn apply(ops: &mut [Op], pack: &Pack) -> bool {
   let mut changed = false;
   for op in ops {
      let (text_view, props) = match op {
         Op::Create { kind, props, .. } => (*kind == ViewKind::Text, props),
         Op::Update { props, .. } => (false, props),
         _ => continue,
      };
      let size = match get_prop(props, Prop::FONT_SIZE) {
         Some(Value::F64(size)) => *size,
         _ => 16.0,
      } * 1.15;
      let spans = props.iter_mut().find(|(key, _)| *key == prop!("spans"));
      if let Some((_, Value::Arr(spans))) = spans {
         changed |= rewrite_spans(pack, spans, size);
         continue;
      }
      // A text view made with plain text and emoji takes spans in place of
      // its text. Text boxes and updates keep theirs.
      if !text_view {
         continue;
      }
      let text = props.iter().find_map(|(key, value)| {
         match value {
            Value::Str(text) if *key == Prop::TEXT && has_emoji(text) => Some(text.clone()),
            _ => None,
         }
      });
      if let Some(text) = text {
         props.push((prop!("spans"), Value::Arr(split_span(pack, &text, size, &[]))));
         changed = true;
      }
   }
   changed
}

#[cfg(test)]
mod tests {
   use super::*;

   fn emoji_of(text: &str) -> Vec<String> {
      runs(text)
         .into_iter()
         .filter_map(|run| {
            match run {
               Run::Emoji(chars) => Some(chars.iter().collect()),
               Run::Text(_) => None,
            }
         })
         .collect()
   }

   #[test]
   fn finds_emoji() {
      assert_eq!(emoji_of("hi 👍🏻 there ❤️"), ["👍🏻", "❤️"]);
      assert_eq!(emoji_of("👨‍👩‍👧 🇷🇴 1️⃣"), ["👨‍👩‍👧", "🇷🇴", "1️⃣"]);
      assert!(emoji_of("© 2026 -> ok").is_empty());
   }

   #[test]
   fn names_pictures() {
      let pack = |naming| Pack {
         url: "{}".to_owned(),
         naming,
      };
      let heart = ['\u{2764}', '\u{FE0F}'];
      assert_eq!(pack(Naming::Twemoji).picture(&heart), "2764");
      assert_eq!(pack(Naming::Unified).picture(&heart), "2764-fe0f");
      assert_eq!(pack(Naming::Noto).picture(&heart), "emoji_u2764");
      assert_eq!(pack(Naming::OpenMoji).picture(&heart), "2764");
   }
}
