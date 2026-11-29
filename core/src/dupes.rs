//! Contacts that are one person twice (or four times: brought from a
//! phone, from Google, from another phone), found and put together.
//!
//! Sure: they share a phone number or an email address, and their names
//! agree (the same words in any order, one's within the other's, letters
//! with or without their marks: Mīchel and Michel Rebane). A number shared
//! by two names (a family's) joins no one. Maybe: only their name is the
//! same, first and last (five Kadris are five people until the user says
//! otherwise; a first name alone joins no one).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::{Contact, MULTI};

/// Contacts found to be one person: indices into those given.
#[derive(Debug, Clone, PartialEq)]
pub struct Duplicates {
    pub members: Vec<usize>,
    /// They share a number or an address (else only a full name).
    pub sure: bool,
}

/// A phone number as compared: its digits, the last eight (with and
/// without +372, 00372 or a leading 8 they're the same number).
fn number(v: &str) -> Option<String> {
    let d: String = v.chars().filter(char::is_ascii_digit).collect();
    (d.len() >= 6).then(|| d[d.len().saturating_sub(8)..].to_string())
}

fn mail(v: &str) -> Option<String> {
    let v = v.trim().to_lowercase();
    v.contains('@').then_some(v)
}

/// A full name as compared: first and last, both there.
fn full_name(c: &Contact) -> Option<String> {
    let (g, f) = (c.get("given").trim().to_lowercase(), c.get("family").trim().to_lowercase());
    if !g.is_empty() && !f.is_empty() {
        return Some(format!("{g} {f}"));
    }
    let n = c.get("name").trim().to_lowercase();
    (n.split_whitespace().count() >= 2).then_some(n)
}

/// A contact's names as words, lower case, without letters' marks.
fn words(c: &Contact) -> BTreeSet<String> {
    let plain = |ch: char| match ch {
        'ä' | 'á' | 'à' | 'â' | 'ā' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ē' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ī' | 'ï' => 'i',
        'ö' | 'õ' | 'ó' | 'ò' | 'ô' | 'ō' => 'o',
        'ü' | 'ú' | 'ù' | 'û' | 'ū' => 'u',
        'š' => 's',
        'ž' => 'z',
        c => c,
    };
    [c.get("name"), c.get("given"), c.get("family")]
        .iter()
        .flat_map(|v| v.split_whitespace())
        .map(|w| w.to_lowercase().chars().map(plain).filter(|ch| ch.is_alphanumeric()).collect::<String>())
        .filter(|w| !w.is_empty())
        .collect()
}

/// Whether two contacts' names can be one person's: one has none, or one's
/// words are all among the other's.
fn names_agree(a: &Contact, b: &Contact) -> bool {
    let (a, b) = (words(a), words(b));
    a.is_empty() || b.is_empty() || a.is_subset(&b) || b.is_subset(&a)
}

struct Union(Vec<usize>);

impl Union {
    fn find(&mut self, i: usize) -> usize {
        let mut r = i;
        while self.0[r] != r {
            r = self.0[r];
        }
        self.0[i] = r;
        r
    }
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.0[b.max(a)] = a.min(b);
        }
    }
}

/// The groups of `contacts` that are one person, sure ones first, larger first.
pub fn find(contacts: &[Contact]) -> Vec<Duplicates> {
    let mut sure = Union((0..contacts.len()).collect());
    let mut by: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, c) in contacts.iter().enumerate() {
        for (_, v) in c.multi("phone") {
            if let Some(n) = number(&v) {
                by.entry(format!("phone {n}")).or_default().push(i);
            }
        }
        for (_, v) in c.multi("email") {
            if let Some(m) = mail(&v) {
                by.entry(format!("email {m}")).or_default().push(i);
            }
        }
    }
    for list in by.values() {
        for (k, &a) in list.iter().enumerate() {
            for &b in &list[k + 1..] {
                if names_agree(&contacts[a], &contacts[b]) {
                    sure.join(a, b);
                }
            }
        }
    }
    // Then by full name: a group (or a contact) joining another only by name is a maybe.
    let mut named: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, c) in contacts.iter().enumerate() {
        if let Some(n) = full_name(c) {
            named.entry(n).or_default().push(i);
        }
    }
    let mut all = Union((0..contacts.len()).collect());
    for i in 0..contacts.len() {
        let r = sure.find(i);
        all.join(i, r);
    }
    for list in named.values() {
        for w in list.windows(2) {
            all.join(w[0], w[1]);
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..contacts.len() {
        let r = all.find(i);
        groups.entry(r).or_default().push(i);
    }
    let mut out: Vec<Duplicates> = groups
        .into_values()
        .filter(|m| m.len() > 1)
        .map(|members| {
            let first = sure.find(members[0]);
            let sure = members.iter().all(|&m| sure.find(m) == first);
            Duplicates { members, sure }
        })
        .collect();
    out.sort_by(|a, b| b.sure.cmp(&a.sure).then(b.members.len().cmp(&a.members.len())).then(a.members.cmp(&b.members)));
    out
}

/// What contacts put together say: every number, address and email once,
/// and for each single value (name, birthday…) the one value if they agree,
/// else the choices (the first that of the contact listed first).
#[derive(Debug, Clone, PartialEq)]
pub struct Merged {
    pub values: BTreeMap<String, String>,
    /// Single values they disagree on: key, the values (no two the same).
    pub choices: Vec<(String, Vec<String>)>,
}

/// Keys a merge leaves out: bookkeeping of a record, not the person's.
const NOT_MERGED: [&str; 3] = ["type", "size", "mtime"];

pub fn merge(contacts: &[&Contact]) -> Merged {
    let mut values: BTreeMap<String, String> = BTreeMap::new();
    let mut choices: Vec<(String, Vec<String>)> = Vec::new();
    let multi = |k: &str| MULTI.iter().any(|m| k == *m || k.starts_with(&format!("{m}:")));
    let singles: BTreeSet<&String> = contacts.iter().flat_map(|c| c.values.keys()).filter(|k| !multi(k) && !NOT_MERGED.contains(&k.as_str())).collect();
    for key in singles {
        let mut seen: Vec<String> = Vec::new();
        for c in contacts {
            let v = c.get(key).trim();
            if !v.is_empty() && !seen.iter().any(|s| s.eq_ignore_ascii_case(v)) {
                seen.push(v.to_string());
            }
        }
        if let Some(first) = seen.first() {
            values.insert(key.clone(), first.clone());
        }
        if seen.len() > 1 {
            choices.push((key.clone(), seen));
        }
    }
    let mut out = Contact { values, ..Default::default() };
    for kind in MULTI {
        let same = |a: &str, b: &str| match kind {
            "phone" => number(a).is_some() && number(a) == number(b),
            "email" => a.trim().eq_ignore_ascii_case(b.trim()),
            _ => a.trim().to_lowercase() == b.trim().to_lowercase(),
        };
        let mut items: Vec<(String, String)> = Vec::new();
        for c in contacts {
            for (label, v) in c.multi(kind) {
                if !items.iter().any(|(_, w)| same(w, &v)) {
                    items.push((label, v));
                }
            }
        }
        out.set_multi(kind, &items);
    }
    Merged { values: out.values, choices }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(pairs: &[(&str, &str)]) -> Contact {
        let mut c = Contact::new("isiklik");
        for (k, v) in pairs {
            c.values.insert(k.to_string(), v.to_string());
        }
        c
    }

    #[test]
    fn one_person_four_times() {
        // As in a real address book: one Mikk brought from three places.
        let list = vec![
            c(&[("given", "Mikk"), ("family", "Kruusalu"), ("email", "kruusalu.mikk@gmail.com"), ("birthday", "1999-12-06")]),
            c(&[("given", "Mikk"), ("family", "Kruusalu"), ("phone", "+37253030327"), ("email", "Kruusalu.Mikk@gmail.com"), ("birthday", "2000-12-06")]),
            c(&[("given", "Mikk"), ("family", "Kruusalu"), ("phone", "53030327")]),
            c(&[("given", "Kadri")]),
            c(&[("given", "Kadri"), ("phone", "5551234")]),
            c(&[("given", "Lauri"), ("family", "Mölder")]),
            c(&[("given", "Lauri"), ("family", "Mölder")]),
            // A family's number: two people.
            c(&[("given", "Martin"), ("family", "Meigas"), ("phone", "5112233")]),
            c(&[("given", "Merili"), ("family", "Kahro"), ("phone", "+372 511 2233")]),
            // Marks and order: one person.
            c(&[("given", "Mīchel"), ("email", "m@r.ee")]),
            c(&[("given", "Michel"), ("family", "Rebane"), ("email", "M@R.ee")]),
            c(&[("given", "Rebane"), ("family", "Michel"), ("email", "m@r.ee")]),
        ];
        let d = find(&list);
        assert_eq!(
            d,
            [Duplicates { members: vec![0, 1, 2], sure: true }, Duplicates { members: vec![9, 10, 11], sure: true }, Duplicates { members: vec![5, 6], sure: false }],
            "Kadri by her first name alone is no one's duplicate, nor two names of one number"
        );

        let m = merge(&[&list[0], &list[1], &list[2]]);
        assert_eq!(m.values.get("email").map(String::as_str), Some("kruusalu.mikk@gmail.com"), "one address, in either case");
        assert!(!m.values.contains_key("email:other2"));
        assert_eq!(m.values.get("phone").map(String::as_str), Some("+37253030327"), "one number, with or without +372");
        assert!(!m.values.keys().any(|k| k.starts_with("phone:")));
        assert_eq!(m.values.get("birthday").map(String::as_str), Some("1999-12-06"));
        assert_eq!(m.choices, [("birthday".to_string(), vec!["1999-12-06".to_string(), "2000-12-06".to_string()])]);
    }

    #[test]
    fn numbers_compared() {
        assert_eq!(number("+372 5303 0327"), number("53030327"));
        assert_eq!(number("00372 53030327"), number("5303-0327"));
        assert_eq!(number("12"), None);
    }
}
