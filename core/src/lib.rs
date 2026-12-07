//! Contacts on vØrk storage: the `type=contact` records of ADR-0024, in the user's
//! own library `me` (their address book, the same records ADR-0020 uses to
//! share with people) and in any library holding contacts (a club's shared
//! address book). Front ends (GTK now, others later) share this.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use libvork::{AttrValue, Client, RecordView, Request, Response, TxStep};

pub mod dupes;

/// The user's own library: their address book.
pub const ME: &str = "me";
/// What a contact is (ADR-0025): Haiku People's type.
pub const TYPE: &str = libvork::types::PERSON;

/// The labelled kinds of value a contact has several of (`email:work`).
pub const MULTI: [&str; 3] = ["email", "phone", "address"];
/// The single values, in the order a card shows them.
pub const FIELDS: [(&str, &str); 9] = [
    ("name", "Name"),
    ("given", "First name"),
    ("family", "Last name"),
    ("org", "Organisation"),
    ("role", "Role"),
    ("birthday", "Birthday"),
    ("url", "Website"),
    // Their LXMF address (Reticulum: Sideband, NomadNet, MeshChat): 32 hex digits.
    ("lxmf", "LXMF address"),
    ("note", "Note"),
];

/// A contact: where it lives, its record (none until saved), its values.
/// Keys other than the ones this app edits (`vork:node`, an app's
/// own) are kept as they are.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Contact {
    pub ns: String,
    pub id: Option<String>,
    pub values: BTreeMap<String, String>,
    /// Its own picture: the record's content (a read-cap), when it has one.
    pub picture: Option<String>,
}

impl Contact {
    pub fn new(ns: &str) -> Contact {
        Contact { ns: ns.into(), ..Default::default() }
    }

    fn from_record(ns: &str, r: &RecordView) -> Contact {
        let values = r
            .attrs
            .iter()
            .filter_map(|(k, v)| match v {
                AttrValue::Str(s) => Some((k.clone(), s.clone())),
                _ => None,
            })
            .collect();
        let picture = r.blocks.first().filter(|cap| !cap.ends_with(":0")).cloned();
        Contact { ns: ns.into(), id: Some(r.id.clone()), values, picture }
    }

    pub fn get(&self, key: &str) -> &str {
        self.values.get(key).map(String::as_str).unwrap_or("")
    }

    /// The name to show: the petname, else first and last name, else an
    /// address or number, else "No name".
    pub fn display_name(&self) -> String {
        let full = [self.get("given"), self.get("family")].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" ");
        [self.get("name").to_string(), full, self.get("email").to_string(), self.get("phone").to_string()]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or_else(|| "No name".into())
    }

    /// A line under the name: organisation, else the first address or number.
    pub fn summary(&self) -> String {
        [self.get("org"), self.get("email"), self.get("phone")].into_iter().find(|s| !s.is_empty()).unwrap_or("").to_string()
    }

    /// Values of a labelled kind: (label, value), the unlabelled one first
    /// (label "").
    pub fn multi(&self, kind: &str) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self
            .values
            .iter()
            .filter_map(|(k, v)| {
                if k == kind {
                    Some((String::new(), v.clone()))
                } else {
                    k.strip_prefix(kind).and_then(|r| r.strip_prefix(':')).map(|l| (l.to_string(), v.clone()))
                }
            })
            .collect();
        out.sort_by(|a, b| (!a.0.is_empty(), &a.0).cmp(&(!b.0.is_empty(), &b.0)));
        out
    }

    /// Replaces the values of a labelled kind.
    pub fn set_multi(&mut self, kind: &str, items: &[(String, String)]) {
        self.values.retain(|k, _| !(k == kind || k.starts_with(&format!("{kind}:"))));
        let mut used: Vec<String> = Vec::new();
        for (label, value) in items {
            let value = value.trim();
            if value.is_empty() {
                continue;
            }
            let label = label.trim().to_lowercase().replace([' ', ':'], "-");
            let mut key = if label.is_empty() { kind.to_string() } else { format!("{kind}:{label}") };
            // Two of one label: the second gets a number.
            let mut n = 2;
            while used.contains(&key) {
                key = format!("{kind}:{}{n}", if label.is_empty() { "other" } else { &label });
                n += 1;
            }
            used.push(key.clone());
            self.values.insert(key, value.to_string());
        }
    }

    pub fn set(&mut self, key: &str, value: &str) {
        let value = value.trim();
        if value.is_empty() {
            self.values.remove(key);
        } else {
            self.values.insert(key.into(), value.into());
        }
    }

    /// Whether a search matches it: every word somewhere in its values.
    pub fn matches(&self, search: &str) -> bool {
        let text = self.values.values().map(|v| v.to_lowercase()).collect::<Vec<_>>().join(" ");
        search.split_whitespace().all(|w| text.contains(&w.to_lowercase()))
    }

    /// Initials for an avatar.
    pub fn initials(&self) -> String {
        self.display_name().split_whitespace().filter_map(|w| w.chars().next()).take(2).collect::<String>().to_uppercase()
    }
}

/// A record that points at a contact: a photo it's in, an event it's at.
#[derive(Debug, Clone, PartialEq)]
pub struct Related {
    pub ns: String,
    pub id: String,
    /// `image`, `event`, or the record's `type`.
    pub kind: String,
    pub title: String,
    /// When: an event's start, a photo's `taken`.
    pub when: String,
}

impl Related {
    fn from_record(ns: &str, r: &RecordView) -> Related {
        let get = |k: &str| {
            r.attrs.iter().find(|(key, _)| key == k).and_then(|(_, v)| match v {
                AttrValue::Str(s) => Some(s.clone()),
                _ => None,
            })
        };
        // Its title, else the name it has in the library's tree, else the file's own name.
        let title = get("title").or_else(|| get("path").map(|p| p.rsplit('/').next().unwrap_or(&p).to_string())).or_else(|| get("name")).unwrap_or_else(|| r.id.clone());
        Related { ns: ns.into(), id: r.id.clone(), kind: get("type").unwrap_or_default(), title, when: get("start").or_else(|| get("taken")).unwrap_or_default() }
    }

    pub fn is_photo(&self) -> bool {
        self.kind.starts_with("image/") || self.kind == "image" || self.kind == "photo"
    }
}

/// The record that says what a library is for (ADR-0032).
pub const LIBRARY_TYPE: &str = "vork.library";

/// Whether a library's `vork.library` records (the answer to a query for
/// them) say it's for `word`: `for` a list, or words separated by commas.
pub fn made_for(answer: Result<Response, String>, word: &str) -> bool {
    let Ok(Response::Records { records }) = answer else { return false };
    records.iter().flat_map(|r| r.attrs.iter()).any(|(k, v)| {
        k == "for"
            && match v {
                AttrValue::List(items) => items.iter().any(|i| matches!(i, AttrValue::Str(s) if s == word)),
                AttrValue::Str(s) => s.split(',').any(|w| w.trim() == word),
                _ => false,
            }
    })
}

/// What this device may do in a library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
    Grant,
}

fn access_of(v: &libvork::NsView) -> Access {
    // Made here (the address names this device's writer as its creator):
    // all rights, grants recorded or not yet.
    if v.address.split(':').nth(2).is_some_and(|creator| creator == v.own_writer) {
        return Access::Grant;
    }
    let rights = v.writers.iter().find(|(w, _)| *w == v.own_writer).map(|(_, r)| r.clone()).unwrap_or_default();
    if rights.iter().any(|r| r == "grant") {
        Access::Grant
    } else if rights.iter().any(|r| r == "write") {
        Access::Write
    } else {
        Access::Read
    }
}

/// Opens a connection to `vorkd` some other way than its socket (on
/// Android: from the vØrk storage app's access service).
#[cfg(unix)]
pub type Connector = Box<dyn Fn() -> Result<std::os::unix::net::UnixStream, String> + Send + Sync>;

/// The connection to `vorkd`: a small runtime for libvork' async client.
pub struct Book {
    rt: tokio::runtime::Runtime,
    store: PathBuf,
    #[cfg(unix)]
    connector: Option<Connector>,
}

impl Default for Book {
    fn default() -> Self {
        Self::new()
    }
}

impl Book {
    /// The daemon of the default store (`$VORK_STORE`, else the platform default).
    pub fn new() -> Self {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a tokio runtime");
        Book {
            rt,
            store: libvork::default_store_dir(),
            #[cfg(unix)]
            connector: None,
        }
    }

    /// Connections from `connector` instead of the daemon's socket.
    #[cfg(unix)]
    pub fn with_connector(connector: Connector) -> Self {
        Book { connector: Some(connector), ..Self::new() }
    }

    fn client(&self) -> Result<Client, String> {
        #[cfg(unix)]
        if let Some(connect) = &self.connector {
            let stream = connect()?;
            return self.rt.block_on(async { Client::from_std(stream) }).map_err(|e| e.to_string());
        }
        self.rt.block_on(Client::connect(&self.store)).map_err(|e| e.to_string())
    }

    fn record(&self, c: &mut Client, ns: &str, id: &str) -> Option<RecordView> {
        match self.call(c, Request::RecordGet { ns: ns.into(), id: id.into() }) {
            Ok(Response::Records { records }) => records.into_iter().next(),
            _ => None,
        }
    }

    /// Contacts that are one person, put together into `keep`: it gets
    /// `values` (what [`dupes::merge`] made of them, choices made), what
    /// pointed at the others (photos they're in, with their faces there;
    /// events they're at) points at it, and the others go. Returns it as saved.
    pub fn merge(&self, keep: &Contact, values: BTreeMap<String, String>, others: &[Contact], libraries: &[String]) -> Result<Contact, String> {
        let keep_id = keep.id.clone().ok_or("a contact not saved yet")?;
        let mut merged = keep.clone();
        merged.values = values;
        for k in ["type", "size", "mtime"] {
            if let Some(v) = keep.values.get(k) {
                merged.values.insert(k.into(), v.clone());
            }
        }
        let saved = self.save(&merged, Some(keep))?;
        let mut c = self.client()?;
        // Their profile photo, taken from another: its face too.
        if keep.values.get("photo") != saved.values.get("photo") {
            if let Some(from) = others.iter().find(|o| o.values.get("photo") == saved.values.get("photo")) {
                let face = from.id.as_ref().and_then(|id| self.record(&mut c, &from.ns, id)).and_then(|r| r.attrs.into_iter().find(|(k, _)| k == "photo.face")).map(|(_, v)| v);
                if let Some(face) = face {
                    self.call(&mut c, Request::RecordSet { ns: keep.ns.clone(), id: keep_id.clone(), attrs: vec![("photo.face".into(), face)], unset: vec![], data: None })?;
                }
            }
        }
        let name = saved.display_name();
        for other in others {
            let Some(oid) = &other.id else { continue };
            for ns in libraries {
                let mut steps = Vec::new();
                for (key, with) in [("person", Some("face")), ("attendee", None)] {
                    let Ok(Response::Records { records }) = self.call(&mut c, Request::Query { ns: ns.clone(), terms: vec![format!("has:{key}:{oid}")], at: None }) else { continue };
                    for r in records {
                        let has = |k: &str| r.attrs.iter().find(|(a, _)| a == k).map(|(_, v)| v.clone());
                        let (from, to) = (format!("{key}:{oid}"), format!("{key}:{keep_id}"));
                        let mut attrs = Vec::new();
                        let mut unset = vec![from.clone()];
                        if has(&to).is_none() {
                            let v = if key == "person" { AttrValue::Str(name.clone()) } else { has(&from).unwrap_or(AttrValue::Str(name.clone())) };
                            attrs.push((to, v));
                        }
                        if let Some(w) = with {
                            let (ff, tf) = (format!("{w}:{oid}"), format!("{w}:{keep_id}"));
                            if let Some(face) = has(&ff) {
                                if has(&tf).is_none() {
                                    attrs.push((tf, face));
                                }
                                unset.push(ff);
                            }
                        }
                        steps.push(TxStep::Set { id: r.id, attrs, unset, data: None, blocks: None });
                    }
                }
                for chunk in steps.chunks(200) {
                    self.call(&mut c, Request::Transaction { ns: ns.clone(), steps: chunk.to_vec() })?;
                }
            }
            self.delete(other)?;
        }
        Ok(saved)
    }

    /// A photo's (`ns`, `id`) small picture, `side` pixels square (its middle), JPEG.
    pub fn thumbnail(&self, ns: &str, id: &str, side: u32) -> Option<Vec<u8>> {
        let mut c = self.client().ok()?;
        let r = self.record(&mut c, ns, id)?;
        let role = |name: &str| match r.attrs.iter().find(|(k, _)| k == &format!("block:{name}")) {
            Some((_, AttrValue::Int(i))) if *i > 0 => r.blocks.get(*i as usize).cloned(),
            _ => None,
        };
        let small = r.blocks.first().filter(|cap| cap.rsplit(':').next().and_then(|s| s.parse::<u64>().ok()).is_some_and(|s| s <= 4 << 20)).cloned();
        let cap = role("thumb").or_else(|| role("preview")).or(small)?;
        let size: u64 = cap.rsplit(':').next()?.parse().ok()?;
        match self.call(&mut c, Request::ReadRange { cap, ns: Some(ns.into()), offset: 0, len: size, wait_ms: 30_000 }) {
            Ok(Response::Range { data }) => cut(&data, None, side),
            _ => None,
        }
    }

    /// Makes photo `photo_id` (in `ns`) the contact's profile photo, their
    /// face on it (`face:<contact id>`, where the photo says) what's shown.
    pub fn set_profile_photo(&self, contact: &Contact, ns: &str, photo_id: &str) -> Result<(), String> {
        let id = contact.id.clone().ok_or("a contact not saved yet")?;
        let mut c = self.client()?;
        let face = self.record(&mut c, ns, photo_id).and_then(|r| r.attrs.into_iter().find(|(k, _)| *k == format!("face:{id}"))).map(|(_, v)| v);
        let mut attrs = vec![("photo".to_string(), AttrValue::Str(photo_id.into()))];
        let mut unset = Vec::new();
        match face {
            Some(f) => attrs.push(("photo.face".into(), f)),
            None => unset.push("photo.face".to_string()),
        }
        self.call(&mut c, Request::RecordSet { ns: contact.ns.clone(), id, attrs, unset, data: None }).map(|_| ())
    }

    fn call(&self, c: &mut Client, req: Request) -> Result<Response, String> {
        match self.rt.block_on(c.call(req)).map_err(|e| e.to_string())? {
            Response::Error { message } => Err(message),
            r => Ok(r),
        }
    }

    /// Every library this device has (for what points at a contact: photos,
    /// calendars), `me` first.
    pub fn all_libraries(&self) -> Result<Vec<String>, String> {
        let mut c = self.client()?;
        let mut names = match self.call(&mut c, Request::Namespaces)? {
            Response::Names { names } => names,
            _ => Vec::new(),
        };
        names.retain(|n| n != ME && !n.starts_with("ch-"));
        names.insert(0, ME.into());
        Ok(names)
    }

    /// The libraries this device may add records to (a new contact's place):
    /// `me` last, the rest by name.
    pub fn writable_libraries(&self) -> Result<Vec<String>, String> {
        let mut c = self.client()?;
        let mut names = match self.call(&mut c, Request::Namespaces)? {
            Response::Names { names } => names,
            _ => Vec::new(),
        };
        names.retain(|n| n != ME && !n.starts_with("ch-"));
        names.retain(|n| matches!(self.call(&mut c, Request::NsInfo { ns: n.clone() }), Ok(Response::Namespace(v)) if access_of(&v) != Access::Read));
        names.sort_by_key(|n| n.to_lowercase());
        names.push(ME.into());
        Ok(names)
    }

    /// What a library's box in the sidebar says: contacts, access, whether it's yours.
    pub fn library_line(&self, ns: &str, contacts: usize) -> String {
        let count = match contacts {
            1 => "1 contact".to_string(),
            n => format!("{n} contacts"),
        };
        if ns == ME {
            return format!("{count} · your address book");
        }
        let Ok(mut c) = self.client() else { return count };
        match self.call(&mut c, Request::NsInfo { ns: ns.into() }) {
            Ok(Response::Namespace(v)) => {
                let access = match access_of(&v) {
                    Access::Read => "read only",
                    Access::Write => "read and write",
                    Access::Grant => "read, write and invite",
                };
                // The address names its creator: this device's writer key when it's yours.
                let yours = v.address.split(':').nth(2).is_some_and(|creator| creator == v.own_writer);
                if yours { format!("{count} · {access} · yours") } else { format!("{count} · {access}") }
            }
            _ => count,
        }
    }

    /// Public libraries heard announced on the network (ADR-0029) that hold
    /// contacts, newest first.
    pub fn heard(&self) -> Result<Vec<libvork::HeardLibrary>, String> {
        let mut c = self.client()?;
        match self.call(&mut c, Request::HeardLibraries)? {
            Response::Heard { libraries } => Ok(libraries.into_iter().filter(|l| !l.readable || l.has.iter().any(|(t, _)| libvork::types::is(t, TYPE))).collect()),
            _ => Err("unexpected answer".into()),
        }
    }

    /// Joins a heard library, lazily, asking the node that announced it
    /// first. Its name here.
    pub fn join_heard(&self, l: &libvork::HeardLibrary) -> Result<String, String> {
        let base = libvork::link::suggest_name(if l.name.trim().is_empty() { "library" } else { &l.name });
        let mut c = self.client()?;
        let taken = match self.call(&mut c, Request::Namespaces)? {
            Response::Names { names } => names,
            _ => Vec::new(),
        };
        let name = std::iter::once(base.clone()).chain((2..).map(|i| format!("{base}-{i}"))).find(|n| !taken.contains(n)).expect("a free name");
        self.call(&mut c, Request::NsJoin { ns: name.clone(), address: l.address.clone(), from: vec![l.node.clone()], lazy: true })?;
        Ok(name)
    }

    /// The libraries holding contacts or made for them: by name, `me` last.
    pub fn libraries(&self) -> Result<Vec<String>, String> {
        let mut c = self.client()?;
        let mut names = match self.call(&mut c, Request::Namespaces)? {
            Response::Names { names } => names,
            _ => Vec::new(),
        };
        names.retain(|n| n != ME && !n.starts_with("ch-"));
        // Libraries holding contacts (a family's address book), and those
        // made for contacts (ADR-0032; a new one, empty yet); others
        // (calendars, photos) are left to the apps for them.
        names.retain(|n| {
            made_for(self.call(&mut c, Request::Query { ns: n.clone(), terms: vec![format!("type={LIBRARY_TYPE}")], at: None }), "contacts")
                || libvork::types::terms(TYPE).into_iter().any(|t| matches!(self.call(&mut c, Request::Query { ns: n.clone(), terms: vec![t], at: None }), Ok(Response::Records { records }) if !records.is_empty()))
        });
        names.sort_by_key(|n| n.to_lowercase());
        names.push(ME.into());
        Ok(names)
    }

    /// Whether library `ns` can be read here (an app sees only those it was let in to).
    pub fn may_read(&self, ns: &str) -> bool {
        let Ok(mut c) = self.client() else { return false };
        matches!(self.call(&mut c, Request::NsInfo { ns: ns.into() }), Ok(Response::Namespace(_)))
    }

    /// A query's answer through the program's cache: what changed since it
    /// was last asked, not every record again.
    fn cached(&self, c: &mut Client, ns: &str, terms: Vec<String>) -> Result<Vec<RecordView>, String> {
        self.rt.block_on(libvork::shared_query_cache().lock().unwrap().query(c, ns, &terms)).map_err(|e| e.to_string())
    }

    /// The contacts in `libraries`, by name.
    pub fn contacts(&self, libraries: &[String]) -> Result<Vec<Contact>, String> {
        let mut c = self.client()?;
        let mut out = Vec::new();
        for ns in libraries {
            // Under the type and the name it had before (ADR-0025).
            for term in libvork::types::terms(TYPE) {
                match self.cached(&mut c, ns, vec![term]) {
                    Ok(records) => out.extend(records.iter().map(|r| Contact::from_record(ns, r))),
                    // A library not here yet (`me` before anything was saved),
                    // or one an app wasn't let in to: none.
                    Err(e) if e.contains("no library") || e.contains("no namespace") || e.contains("may not use") => {}
                    Err(e) => return Err(format!("{ns}: {e}")),
                }
            }
        }
        out.sort_by_cached_key(|c| c.display_name().to_lowercase());
        Ok(out)
    }

    /// Saves a contact: a new record, or what changed in its record (keys it
    /// no longer has are unset). Returns it as saved.
    pub fn save(&self, contact: &Contact, before: Option<&Contact>) -> Result<Contact, String> {
        let mut c = self.client()?;
        let attrs: Vec<(String, AttrValue)> = contact
            .values
            .iter()
            .filter(|(k, v)| before.is_none_or(|b| b.values.get(*k) != Some(*v)))
            .map(|(k, v)| (k.clone(), AttrValue::Str(v.clone())))
            .collect();
        let req = match &contact.id {
            Some(id) => {
                let unset = before.map(|b| b.values.keys().filter(|k| !contact.values.contains_key(*k)).cloned().collect()).unwrap_or_default();
                Request::RecordSet { ns: contact.ns.clone(), id: id.clone(), attrs, unset, data: None }
            }
            None => {
                let mut attrs = attrs;
                attrs.push(("type".into(), AttrValue::Str(TYPE.into())));
                Request::RecordCreate { ns: contact.ns.clone(), attrs, data: None }
            }
        };
        match self.call(&mut c, req)? {
            Response::Records { records } => records.first().map(|r| Contact::from_record(&contact.ns, r)).ok_or_else(|| "nothing saved".into()),
            other => Err(format!("unexpected answer: {other:?}")),
        }
    }

    pub fn delete(&self, contact: &Contact) -> Result<(), String> {
        let Some(id) = &contact.id else { return Ok(()) };
        let mut c = self.client()?;
        self.call(&mut c, Request::RecordDelete { ns: contact.ns.clone(), id: id.clone() }).map(|_| ())
    }

    /// Records elsewhere that point at this contact (ADR-0024 references):
    /// photos it's in (`person:<id>`) and events it's at (`attendee:<id>`),
    /// in any library. Newest first by date.
    pub fn related(&self, contact_id: &str, libraries: &[String]) -> Vec<Related> {
        let Ok(mut c) = self.client() else { return Vec::new() };
        let mut out = Vec::new();
        for ns in libraries {
            for key in ["person", "attendee"] {
                let req = Request::Query { ns: ns.clone(), terms: vec![format!("has:{key}:{contact_id}")], at: None };
                if let Ok(Response::Records { records }) = self.call(&mut c, req) {
                    out.extend(records.iter().map(|r| Related::from_record(ns, r)));
                }
            }
        }
        out.sort_by(|a, b| b.when.cmp(&a.when));
        out.dedup_by(|a, b| a.id == b.id);
        out
    }

    /// A record's content, whole (a profile photo), wherever among
    /// `libraries` the record is. At most `max` bytes.
    pub fn content_of(&self, record_id: &str, libraries: &[String], max: u64) -> Option<Vec<u8>> {
        let mut c = self.client().ok()?;
        for ns in libraries {
            let Ok(Response::Records { records }) = self.call(&mut c, Request::RecordGet { ns: ns.clone(), id: record_id.into() }) else { continue };
            let Some(cap) = records.first().and_then(|r| r.blocks.first()).cloned() else { continue };
            let size: u64 = cap.rsplit(':').next().and_then(|s| s.parse().ok()).unwrap_or(max);
            if size > max {
                return None;
            }
            let req = Request::ReadRange { cap, ns: Some(ns.clone()), offset: 0, len: size, wait_ms: 30_000 };
            if let Ok(Response::Range { data }) = self.call(&mut c, req) {
                return Some(data);
            }
        }
        None
    }

    /// Makes `jpeg` (a picture, as a phone gives one) contact `contact`'s own
    /// picture: its record's content.
    pub fn set_picture(&self, contact: &Contact, picture: Vec<u8>) -> Result<(), String> {
        let id = contact.id.clone().ok_or("a contact not saved yet")?;
        let mut c = self.client()?;
        self.call(&mut c, Request::RecordSet { ns: contact.ns.clone(), id, attrs: Vec::new(), unset: Vec::new(), data: Some(picture) }).map(|_| ())
    }

    /// A contact's profile picture, `side` pixels square, JPEG: their own
    /// picture (the record's content: set on a phone, or brought with them)
    /// first, its middle; else cut from their profile photo (`photo = <photo record id>`, wherever among
    /// `libraries`, their own library first) around their face on it
    /// (`photo.face = x1,y1,x2,y2`, fractions of the picture as shown), else
    /// its middle. From the photo's preview (upright already), else the
    /// photo itself when small enough.
    pub fn picture(&self, contact: &Contact, libraries: &[String], side: u32) -> Option<Vec<u8>> {
        let id = contact.id.as_ref()?;
        let mut c = self.client().ok()?;
        let get = |c: &mut Client, ns: &str, id: &str| match self.call(c, Request::RecordGet { ns: ns.into(), id: id.into() }) {
            Ok(Response::Records { records }) => records.into_iter().next(),
            _ => None,
        };
        let face = get(&mut c, &contact.ns, id).and_then(|r| {
            let (_, v) = r.attrs.into_iter().find(|(k, _)| k == "photo.face")?;
            let AttrValue::List(l) = v else { return None };
            let n: Vec<f32> = l.iter().filter_map(|v| match v {
                AttrValue::Float(f) => Some(*f as f32),
                AttrValue::Int(i) => Some(*i as f32),
                _ => None,
            }).collect();
            <[f32; 4]>::try_from(n).ok().filter(|[x1, y1, x2, y2]| x2 > x1 && y2 > y1)
        });
        if let Some(cap) = &contact.picture {
            let size: u64 = cap.rsplit(':').next().and_then(|s| s.parse().ok()).unwrap_or(u64::MAX);
            if size <= 8 << 20 {
                if let Ok(Response::Range { data }) = self.call(&mut c, Request::ReadRange { cap: cap.clone(), ns: Some(contact.ns.clone()), offset: 0, len: size, wait_ms: 30_000 }) {
                    if let Some(jpeg) = cut(&data, None, side) {
                        return Some(jpeg);
                    }
                }
            }
        }
        let photo_id = contact.values.get("photo")?;
        let order = std::iter::once(contact.ns.clone()).chain(libraries.iter().filter(|n| **n != contact.ns).cloned());
        for ns in order {
            let Some(photo) = get(&mut c, &ns, photo_id) else { continue };
            let role = |name: &str| match photo.attrs.iter().find(|(k, _)| k == &format!("block:{name}")) {
                Some((_, AttrValue::Int(i))) if *i > 0 => photo.blocks.get(*i as usize).cloned(),
                _ => None,
            };
            // The original only if small: a preview is all a face needs.
            let small = photo.blocks.first().filter(|cap| cap.rsplit(':').next().and_then(|s| s.parse::<u64>().ok()).is_some_and(|s| s <= 8 << 20)).cloned();
            let Some(cap) = role("preview").or(small).or_else(|| role("thumb")) else { continue };
            let size: u64 = cap.rsplit(':').next().and_then(|s| s.parse().ok())?;
            let Ok(Response::Range { data }) = self.call(&mut c, Request::ReadRange { cap, ns: Some(ns.clone()), offset: 0, len: size, wait_ms: 30_000 }) else { continue };
            return cut(&data, face, side);
        }
        None
    }

    /// Each library's change count: a front end reloads when these differ.
    pub fn change_counts(&self, libraries: &[String]) -> HashMap<String, u64> {
        let Ok(mut c) = self.client() else { return HashMap::new() };
        libraries
            .iter()
            .filter_map(|ns| match self.rt.block_on(c.call(Request::Watch { ns: ns.clone(), since: 0, timeout_ms: 0 })) {
                Ok(Response::Changed { count }) => Some((ns.clone(), count)),
                _ => None,
            })
            .collect()
    }

    /// Waits until one of the libraries in `known` (with their change counts)
    /// changes, for at most `timeout`: whether one did, its count in `known`
    /// brought up to date. vorkd answers the moment a change comes, so a
    /// front end waiting on this (on a thread, with a `Book` of its own)
    /// shows a contact at once instead of asking every few seconds.
    pub fn wait_change(&self, known: &mut HashMap<String, u64>, timeout: std::time::Duration) -> bool {
        let watches: Vec<_> = known.iter().filter_map(|(ns, n)| self.client().ok().map(|c| (c, ns.clone(), *n))).collect();
        if watches.is_empty() {
            std::thread::sleep(timeout.min(std::time::Duration::from_secs(5)));
            return false;
        }
        match self.rt.block_on(libvork::watch_any(watches, timeout)) {
            Ok(Some((ns, count))) => {
                known.insert(ns, count);
                // Changes come in bursts (a sync merging many): a second
                // more, then every count as it is, so one reload takes them all.
                std::thread::sleep(std::time::Duration::from_secs(1));
                let libraries: Vec<String> = known.keys().cloned().collect();
                known.extend(self.change_counts(&libraries));
                true
            }
            Ok(None) => false,
            // vorkd away (restarting): not at once again.
            Err(_) => {
                std::thread::sleep(std::time::Duration::from_secs(5));
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_face_cut_out() {
        // A 200 × 100 picture, white with a black square at 140–160, 40–60.
        let mut img = image::RgbImage::from_pixel(200, 100, image::Rgb([255, 255, 255]));
        for x in 140..160 {
            for y in 40..60 {
                img.put_pixel(x, y, image::Rgb([0, 0, 0]));
            }
        }
        let mut png = std::io::Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let jpeg = cut(png.get_ref(), Some([0.7, 0.4, 0.8, 0.6]), 64).unwrap();
        let out = image::load_from_memory(&jpeg).unwrap().to_rgb8();
        assert_eq!(out.dimensions(), (64, 64));
        assert!(out.get_pixel(32, 32)[0] < 60, "the face in the middle");
        assert!(out.get_pixel(1, 1)[0] > 200, "room round it");
        assert!(cut(png.get_ref(), None, 32).is_some());
    }

    #[test]
    fn labelled_values() {
        let mut c = Contact::new(ME);
        c.set_multi("email", &[("".into(), "a@x.ee".into()), ("Work".into(), "a@work.ee".into()), ("work".into(), "b@work.ee".into()), ("home".into(), " ".into())]);
        assert_eq!(c.get("email"), "a@x.ee");
        assert_eq!(c.get("email:work"), "a@work.ee");
        assert_eq!(c.get("email:work2"), "b@work.ee");
        assert_eq!(c.multi("email").len(), 3);
        assert_eq!(c.multi("email")[0], ("".to_string(), "a@x.ee".to_string()));
        c.set_multi("email", &[("home".into(), "h@x.ee".into())]);
        assert_eq!(c.multi("email"), [("home".to_string(), "h@x.ee".to_string())]);
    }

    #[test]
    fn names_and_search() {
        let mut c = Contact::new(ME);
        assert_eq!(c.display_name(), "No name");
        c.set("given", "Mari");
        c.set("family", "Maasikas");
        assert_eq!(c.display_name(), "Mari Maasikas");
        assert_eq!(c.initials(), "MM");
        c.set("name", "Ema");
        assert_eq!(c.display_name(), "Ema");
        c.set("org", "Prangli kool");
        assert!(c.matches("prangli ema") && !c.matches("tallinn"));
        c.set("org", "  ");
        assert_eq!(c.get("org"), "");
    }
}

/// A square of `bytes`' picture around `face` (fractions; its middle if
/// none), with room round the face, `side` pixels, JPEG.
pub fn cut(bytes: &[u8], face: Option<[f32; 4]>, side: u32) -> Option<Vec<u8>> {
    let img = image::load_from_memory(bytes).ok()?.to_rgb8();
    let (w, h) = (img.width() as f32, img.height() as f32);
    let (left, top, s) = match face {
        Some([x1, y1, x2, y2]) => {
            let (cx, cy) = ((x1 + x2) / 2.0 * w, (y1 + y2) / 2.0 * h);
            let s = (((x2 - x1) * w).max((y2 - y1) * h) * 1.8).min(w).min(h).max(1.0);
            ((cx - s / 2.0).clamp(0.0, w - s), (cy - s / 2.0).clamp(0.0, h - s), s)
        }
        None => {
            let s = w.min(h);
            ((w - s) / 2.0, (h - s) / 2.0, s)
        }
    };
    let square = image::imageops::crop_imm(&img, left as u32, top as u32, s as u32, s as u32).to_image();
    let small = image::imageops::resize(&square, side, side, image::imageops::FilterType::Triangle);
    let mut out = std::io::Cursor::new(Vec::new());
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85).encode_image(&small).ok()?;
    Some(out.into_inner())
}
