//! Word diff between two versions of a message, as Valenced's `diff.ts`: an
//! LCS over runs of spaces and non-spaces, then a character diff inside each
//! replaced run when enough letters stay.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
   Same(String),
   Removed(String),
   Added(String),
}

/// Above this many token pairs the diff gives up and shows a whole swap.
const MAX_CELLS: usize = 250_000;

fn tokens(text: &str) -> Vec<&str> {
   let mut out = Vec::new();
   let mut start = 0;
   let mut space = None;
   for (at, c) in text.char_indices() {
      let is_space = c.is_whitespace();
      if space.is_some_and(|was| was != is_space) {
         out.push(&text[start..at]);
         start = at;
      }
      space = Some(is_space);
   }
   if start < text.len() {
      out.push(&text[start..]);
   }
   out
}

/// The LCS edit script between `a` and `b`, or `None` when it would be too big.
fn script<T: PartialEq>(a: &[T], b: &[T]) -> Option<Vec<(u8, usize)>> {
   let (n, m) = (a.len(), b.len());
   if n.saturating_mul(m) > MAX_CELLS {
      return None;
   }
   let width = m + 1;
   let mut table = vec![0u16; (n + 1) * width];
   for i in (0..n).rev() {
      for j in (0..m).rev() {
         table[i * width + j] = if a[i] == b[j] {
            table[(i + 1) * width + j + 1].saturating_add(1)
         } else {
            table[(i + 1) * width + j].max(table[i * width + j + 1])
         };
      }
   }
   // 0 same, 1 removed (index into a), 2 added (index into b).
   let mut out = Vec::with_capacity(n + m);
   let (mut i, mut j) = (0, 0);
   while i < n && j < m {
      if a[i] == b[j] {
         out.push((0, i));
         i += 1;
         j += 1;
      } else if table[(i + 1) * width + j] >= table[i * width + j + 1] {
         out.push((1, i));
         i += 1;
      } else {
         out.push((2, j));
         j += 1;
      }
   }
   out.extend((i..n).map(|i| (1, i)));
   out.extend((j..m).map(|j| (2, j)));
   Some(out)
}

fn push(parts: &mut Vec<Part>, part: Part) {
   let text = match &part {
      Part::Same(text) | Part::Removed(text) | Part::Added(text) => text,
   };
   if text.is_empty() {
      return;
   }
   match (parts.last_mut(), part) {
      (Some(Part::Same(last)), Part::Same(text))
      | (Some(Part::Removed(last)), Part::Removed(text))
      | (Some(Part::Added(last)), Part::Added(text)) => last.push_str(&text),
      (_, part) => parts.push(part),
   }
}

/// A removed run followed by an added one, diffed by characters when at least
/// half of the longer run's letters stay.
fn refine(removed: &str, added: &str, parts: &mut Vec<Part>) {
   let a = removed.chars().collect::<Vec<_>>();
   let b = added.chars().collect::<Vec<_>>();
   if let Some(script) = script(&a, &b) {
      let kept = script.iter().filter(|(op, _)| *op == 0).count();
      if kept * 2 >= a.len().max(b.len()) {
         for (op, at) in script {
            match op {
               0 => push(parts, Part::Same(a[at].to_string())),
               1 => push(parts, Part::Removed(a[at].to_string())),
               _ => push(parts, Part::Added(b[at].to_string())),
            }
         }
         return;
      }
   }
   push(parts, Part::Removed(removed.to_owned()));
   push(parts, Part::Added(added.to_owned()));
}

pub fn diff(before: &str, after: &str) -> Vec<Part> {
   let a = tokens(before);
   let b = tokens(after);
   let Some(script) = script(&a, &b) else {
      let mut parts = Vec::new();
      push(&mut parts, Part::Removed(before.to_owned()));
      push(&mut parts, Part::Added(after.to_owned()));
      return parts;
   };
   let mut rough = Vec::new();
   for (op, at) in script {
      match op {
         0 => push(&mut rough, Part::Same(a[at].to_owned())),
         1 => push(&mut rough, Part::Removed(a[at].to_owned())),
         _ => push(&mut rough, Part::Added(b[at].to_owned())),
      }
   }
   let mut parts = Vec::new();
   let mut index = 0;
   while index < rough.len() {
      match (&rough[index], rough.get(index + 1)) {
         (Part::Removed(removed), Some(Part::Added(added))) => {
            refine(removed, added, &mut parts);
            index += 2;
         },
         (part, _) => {
            push(&mut parts, part.clone());
            index += 1;
         },
      }
   }
   parts
}
