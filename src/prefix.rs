//! Callsign -> DXCC entity lookup using the prefix lists of cty.csv.

use std::collections::HashMap;

use crate::data::Entity;

pub struct PrefixTable {
    exact: HashMap<String, usize>,
    prefix: HashMap<String, usize>,
    max_len: usize,
}

fn strip_modifiers(tok: &str) -> &str {
    // "UA9(17)[30]" -> "UA9"; modifiers start with one of ( [ < { ~
    let end = tok.find(['(', '[', '<', '{', '~']).unwrap_or(tok.len());
    &tok[..end]
}

impl PrefixTable {
    pub fn new(entities: &[Entity]) -> Self {
        let mut exact = HashMap::new();
        let mut prefix = HashMap::new();
        let mut max_len = 0;
        for (i, e) in entities.iter().enumerate() {
            for tok in &e.prefixes {
                if let Some(call) = tok.strip_prefix('=') {
                    exact.insert(strip_modifiers(call).to_string(), i);
                } else {
                    let p = strip_modifiers(tok).to_string();
                    max_len = max_len.max(p.len());
                    prefix.insert(p, i);
                }
            }
        }
        Self { exact, prefix, max_len }
    }

    pub fn lookup(&self, call: &str) -> Option<usize> {
        let call = call.trim().to_ascii_uppercase();
        if let Some(&i) = self.exact.get(&call) {
            return Some(i);
        }
        let base = effective_call(&call);
        if let Some(&i) = self.exact.get(base) {
            return Some(i);
        }
        let n = base.len().min(self.max_len);
        (1..=n).rev().find_map(|l| base.get(..l).and_then(|p| self.prefix.get(p)).copied())
    }
}

/// Picks the part of a portable call that decides the entity:
/// "TA4SO/P" -> "TA4SO", "VP8/G3XYZ" -> "VP8", "G3XYZ/VP8" -> "VP8".
fn effective_call(call: &str) -> &str {
    let parts: Vec<&str> = call.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 {
        return call;
    }
    const SUFFIXES: [&str; 8] = ["P", "M", "MM", "AM", "QRP", "A", "B", "LH"];
    let meaningful: Vec<&str> = parts
        .iter()
        .copied()
        .filter(|p| !SUFFIXES.contains(p) && !(p.len() == 1 && p.chars().all(|c| c.is_ascii_digit())))
        .collect();
    match meaningful.as_slice() {
        [] => parts[0],
        [one] => one,
        // the shorter part is the prefix of the place being operated from
        [a, b, ..] => {
            if b.len() < a.len() { b } else { a }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::load_entities;

    #[test]
    fn lookups() {
        let e = load_entities();
        let t = PrefixTable::new(&e);
        let p = |c: &str| t.lookup(c).map(|i| e[i].prefix.clone()).unwrap_or_default();
        assert_eq!(p("TA4SO"), "TA");
        assert_eq!(p("TA4SO/P"), "TA");
        assert_eq!(p("DL1ABC"), "DL");
        assert_eq!(p("K1ABC"), "K");
        assert_eq!(p("KL7XYZ"), "KL");
        assert_eq!(p("VP8/G3XYZ"), "VP8");
        assert_eq!(p("G3XYZ"), "G");
        assert_eq!(p("JA1XYZ"), "JA");
    }
}
