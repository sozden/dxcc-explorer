//! User-interface translations.
//!
//! Every language is a flat TOML file (`key = "text"`) in `locales/`.
//! English and Turkish are built in; any extra `*.toml` file placed in a
//! `locales` folder next to the program is picked up at start, so a new
//! language needs no recompiling. Missing keys fall back to English.

use std::collections::HashMap;

pub struct Language {
    pub code: String,
    pub name: String,
    strings: HashMap<String, String>,
}

pub struct I18n {
    langs: Vec<Language>,
    current: usize,
}

const BUILT_IN: [(&str, &str); 2] =
    [("en", include_str!("../locales/en.toml")), ("tr", include_str!("../locales/tr.toml"))];

fn parse(code: &str, text: &str) -> Option<Language> {
    let table: toml::Table = text.parse().ok()?;
    let mut strings = HashMap::new();
    fn walk(prefix: &str, t: &toml::Table, out: &mut HashMap<String, String>) {
        for (k, v) in t {
            let key = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
            match v {
                toml::Value::String(s) => {
                    out.insert(key, s.clone());
                }
                toml::Value::Table(sub) => walk(&key, sub, out),
                _ => {}
            }
        }
    }
    walk("", &table, &mut strings);
    let name = strings.get("language.name").cloned().unwrap_or_else(|| code.to_string());
    Some(Language { code: code.to_string(), name, strings })
}

impl I18n {
    pub fn new(code: &str) -> Self {
        let mut langs: Vec<Language> =
            BUILT_IN.iter().filter_map(|(c, t)| parse(c, t)).collect();
        if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("locales"))) {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for f in rd.flatten() {
                    let p = f.path();
                    if p.extension().is_some_and(|e| e == "toml") {
                        let code = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
                        if let Some(l) = std::fs::read_to_string(&p).ok().and_then(|t| parse(&code, &t)) {
                            // a file with a built-in code overrides the built-in text
                            langs.retain(|x| x.code != l.code);
                            langs.push(l);
                        }
                    }
                }
            }
        }
        let mut s = Self { langs, current: 0 };
        s.set(code);
        s
    }

    pub fn set(&mut self, code: &str) {
        self.current = self.langs.iter().position(|l| l.code == code).unwrap_or(0);
    }

    pub fn code(&self) -> &str {
        &self.langs[self.current].code
    }

    pub fn languages(&self) -> impl Iterator<Item = (&str, &str)> {
        self.langs.iter().map(|l| (l.code.as_str(), l.name.as_str()))
    }

    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        let get = |l: &'a Language| l.strings.get(key).map(String::as_str);
        get(&self.langs[self.current])
            .or_else(|| self.langs.iter().find(|l| l.code == "en").and_then(get))
            .unwrap_or(key)
    }

    /// Translation with `{name}` placeholders filled in.
    pub fn f(&self, key: &str, args: &[(&str, String)]) -> String {
        let mut s = self.t(key).to_string();
        for (k, v) in args {
            s = s.replace(&format!("{{{k}}}"), v);
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_english_key_is_translated() {
        let en = parse("en", BUILT_IN[0].1).unwrap();
        let tr = parse("tr", BUILT_IN[1].1).unwrap();
        let missing: Vec<_> = en.strings.keys().filter(|k| !tr.strings.contains_key(*k)).collect();
        assert!(missing.is_empty(), "missing in tr.toml: {missing:?}");
    }
}
