//! vØrk Contacts for Android: the contacts core to Kotlin through JNI
//! (`org.vork.contacts.Core`), answers as JSON (Kotlin parses them with
//! org.json). The same core as the GTK front end and the vØrk storage app's
//! sync to Android's own Contacts.
//!
//! vorkd's socket is in the vØrk storage app's files, out of this app's
//! reach: every connection comes from the vØrk storage app's access service,
//! asked through `org.vork.contacts.VorkStorage.connect()` (a descriptor, or -1).

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::os::fd::FromRawFd;
use std::sync::OnceLock;

use jni::objects::{GlobalRef, JByteArray, JClass, JString};
use jni::sys::{jbyteArray, jint, jlong, jstring};
use jni::{JNIEnv, JavaVM};
use serde_json::{json, Value};
use vork_contacts_core::{dupes, Book, Contact};

static VM: OnceLock<(JavaVM, GlobalRef)> = OnceLock::new();

thread_local! {
    /// A core per thread (each with its own small runtime).
    static BOOK: RefCell<Option<Book>> = const { RefCell::new(None) };
}

/// A connection from the access service, through Kotlin.
fn connect() -> Result<std::os::unix::net::UnixStream, String> {
    let (vm, class) = VM.get().ok_or("not set up")?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let class: &JClass = class.as_obj().into();
    let fd = env.call_static_method(class, "connect", "()I", &[]).and_then(|v| v.i()).map_err(|e| e.to_string())?;
    if fd < 0 {
        return Err("vØrk storage hasn't let this app in, or isn't running".into());
    }
    // SAFETY: the descriptor was detached from its ParcelFileDescriptor for us.
    Ok(unsafe { std::os::unix::net::UnixStream::from_raw_fd(fd) })
}

fn with<T>(f: impl FnOnce(&Book) -> T) -> T {
    BOOK.with(|b| {
        let mut b = b.borrow_mut();
        f(b.get_or_insert_with(|| Book::with_connector(Box::new(connect))))
    })
}

fn arg(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(Into::into).unwrap_or_default()
}

fn out(env: &mut JNIEnv, s: impl Into<String>) -> jstring {
    env.new_string(s.into()).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

fn bytes(env: &mut JNIEnv, b: Option<Vec<u8>>) -> jbyteArray {
    match b {
        Some(b) => env.byte_array_from_slice(&b).map(JByteArray::into_raw).unwrap_or(std::ptr::null_mut()),
        None => std::ptr::null_mut(),
    }
}

fn value(env: &mut JNIEnv, s: &JString) -> Value {
    serde_json::from_str(&arg(env, s)).unwrap_or_default()
}

fn list(env: &mut JNIEnv, s: &JString) -> Vec<String> {
    serde_json::from_str(&arg(env, s)).unwrap_or_default()
}

fn contact_json(c: &Contact) -> Value {
    json!({
        "ns": c.ns, "id": c.id, "values": c.values, "picture": c.picture,
        "name": c.display_name(), "summary": c.summary(), "initials": c.initials(),
    })
}

fn contact_of(v: &Value) -> Contact {
    let mut c = Contact::new(v["ns"].as_str().unwrap_or(vork_contacts_core::ME));
    c.id = v["id"].as_str().map(String::from);
    c.picture = v["picture"].as_str().map(String::from);
    if let Some(values) = v["values"].as_object() {
        c.values = values.iter().filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string()))).collect();
    }
    c
}

fn error(e: impl std::fmt::Display) -> Value {
    json!({ "error": e.to_string() })
}

/// Called once: the class whose static `connect()` gives connections.
#[no_mangle]
pub extern "system" fn Java_org_vork_contacts_Core_init<'l>(env: JNIEnv<'l>, _: JClass<'l>, storage: JClass<'l>) {
    if VM.get().is_some() {
        return;
    }
    if let (Ok(vm), Ok(class)) = (env.get_java_vm(), env.new_global_ref(storage)) {
        let _ = VM.set((vm, class));
    }
}

/// The libraries holding contacts this app was let in to: `[{name, writable}]`, or `{"error"}`.
#[no_mangle]
pub extern "system" fn Java_org_vork_contacts_Core_libraries<'l>(mut env: JNIEnv<'l>, _: JClass<'l>) -> jstring {
    let r = with(|b| match b.libraries() {
        Ok(names) => {
            let writable = b.writable_libraries().unwrap_or_default();
            // `me` is always listed; an app may not have been let in to it.
            Value::Array(names.iter().filter(|n| *n != vork_contacts_core::ME || b.may_read(n)).map(|n| json!({ "name": n, "writable": writable.contains(n) })).collect())
        }
        Err(e) => error(e),
    });
    out(&mut env, r.to_string())
}

/// The contacts in `libraries` (a JSON array), by name: `[{ns, id, values, picture, name, summary, initials}]`, or `{"error"}`.
#[no_mangle]
pub extern "system" fn Java_org_vork_contacts_Core_contacts<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, libraries: JString<'l>) -> jstring {
    let libraries = list(&mut env, &libraries);
    let r = with(|b| match b.contacts(&libraries) {
        Ok(l) => Value::Array(l.iter().map(contact_json).collect()),
        Err(e) => error(e),
    });
    out(&mut env, r.to_string())
}

/// Saves `contact` (`before`: as it was, or null for a new one): it as saved, or `{"error"}`.
#[no_mangle]
pub extern "system" fn Java_org_vork_contacts_Core_save<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, contact: JString<'l>, before: JString<'l>) -> jstring {
    let (contact, before) = (value(&mut env, &contact), value(&mut env, &before));
    let before = (!before.is_null()).then(|| contact_of(&before));
    let r = with(|b| match b.save(&contact_of(&contact), before.as_ref()) {
        Ok(c) => contact_json(&c),
        Err(e) => error(e),
    });
    out(&mut env, r.to_string())
}

/// Deletes `contact`: "" when fine, else the error.
#[no_mangle]
pub extern "system" fn Java_org_vork_contacts_Core_delete<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, contact: JString<'l>) -> jstring {
    let contact = value(&mut env, &contact);
    let r = with(|b| b.delete(&contact_of(&contact)));
    out(&mut env, r.err().unwrap_or_default())
}

/// `contact`'s profile picture, `side` pixels square (JPEG): their own, else
/// cut around their face on their profile photo. Null if none.
#[no_mangle]
pub extern "system" fn Java_org_vork_contacts_Core_picture<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, contact: JString<'l>, side: jint) -> jbyteArray {
    let contact = value(&mut env, &contact);
    let pic = with(|b| b.picture(&contact_of(&contact), &b.all_libraries().unwrap_or_default(), side.clamp(32, 1024) as u32));
    bytes(&mut env, pic)
}

/// What points at contact `id` in every library here: the photos they're
/// in and the events they're at, newest first: `[{ns, id, kind, title, when, photo}]`.
#[no_mangle]
pub extern "system" fn Java_org_vork_contacts_Core_related<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, id: JString<'l>) -> jstring {
    let id = arg(&mut env, &id);
    let r = with(|b| {
        let libraries = b.all_libraries().unwrap_or_default();
        Value::Array(b.related(&id, &libraries).iter().map(|r| json!({ "ns": r.ns, "id": r.id, "kind": r.kind, "title": r.title, "when": r.when, "photo": r.is_photo() })).collect())
    });
    out(&mut env, r.to_string())
}

/// A photo's small picture, `side` pixels square (JPEG), or null.
#[no_mangle]
pub extern "system" fn Java_org_vork_contacts_Core_thumbnail<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, ns: JString<'l>, id: JString<'l>, side: jint) -> jbyteArray {
    let (ns, id) = (arg(&mut env, &ns), arg(&mut env, &id));
    let pic = with(|b| b.thumbnail(&ns, &id, side.clamp(32, 1024) as u32));
    bytes(&mut env, pic)
}

/// Makes photo `id` (in `ns`) `contact`'s profile photo: "" when fine, else the error.
#[no_mangle]
pub extern "system" fn Java_org_vork_contacts_Core_setProfilePhoto<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, contact: JString<'l>, ns: JString<'l>, id: JString<'l>) -> jstring {
    let (contact, ns, id) = (value(&mut env, &contact), arg(&mut env, &ns), arg(&mut env, &id));
    let r = with(|b| b.set_profile_photo(&contact_of(&contact), &ns, &id));
    out(&mut env, r.err().unwrap_or_default())
}

/// The contacts in `libraries` that are one person: `[{sure, members:
/// [contact…], values: {merged}, choices: [{key, values}]}]`, sure ones first.
#[no_mangle]
pub extern "system" fn Java_org_vork_contacts_Core_duplicates<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, libraries: JString<'l>) -> jstring {
    let libraries = list(&mut env, &libraries);
    let r = with(|b| match b.contacts(&libraries) {
        Ok(all) => Value::Array(
            dupes::find(&all)
                .iter()
                .map(|g| {
                    let members: Vec<&Contact> = g.members.iter().map(|&i| &all[i]).collect();
                    let m = dupes::merge(&members);
                    json!({
                        "sure": g.sure,
                        "members": members.iter().map(|c| contact_json(c)).collect::<Vec<_>>(),
                        "values": m.values,
                        "choices": m.choices.iter().map(|(k, v)| json!({ "key": k, "values": v })).collect::<Vec<_>>(),
                    })
                })
                .collect(),
        ),
        Err(e) => error(e),
    });
    out(&mut env, r.to_string())
}

/// Puts contacts that are one person together: `keep` gets `values` (an
/// object), the photos and events of `others` (an array) point at it, and
/// they go. It as saved, or `{"error"}`.
#[no_mangle]
pub extern "system" fn Java_org_vork_contacts_Core_merge<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, keep: JString<'l>, values: JString<'l>, others: JString<'l>) -> jstring {
    let (keep, values, others) = (value(&mut env, &keep), value(&mut env, &values), value(&mut env, &others));
    let values: BTreeMap<String, String> = values.as_object().into_iter().flatten().filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string()))).collect();
    let others: Vec<Contact> = others.as_array().into_iter().flatten().map(contact_of).collect();
    let r = with(|b| match b.merge(&contact_of(&keep), values, &others, &b.all_libraries().unwrap_or_default()) {
        Ok(c) => contact_json(&c),
        Err(e) => error(e),
    });
    out(&mut env, r.to_string())
}

/// Each library's change count (`libraries` a JSON array): `{name: count}`.
#[no_mangle]
pub extern "system" fn Java_org_vork_contacts_Core_changeCounts<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, libraries: JString<'l>) -> jstring {
    let libraries = list(&mut env, &libraries);
    let r = with(|b| json!(b.change_counts(&libraries)));
    out(&mut env, r.to_string())
}

/// Waits until a library in `known` (`{name: count}`) changes, for at most
/// `timeout_ms`: `{"changed", "known"}`, the counts brought up to date.
#[no_mangle]
pub extern "system" fn Java_org_vork_contacts_Core_waitChange<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, known: JString<'l>, timeout_ms: jlong) -> jstring {
    let mut known: HashMap<String, u64> = serde_json::from_value(value(&mut env, &known)).unwrap_or_default();
    let changed = with(|b| b.wait_change(&mut known, std::time::Duration::from_millis(timeout_ms.max(0) as u64)));
    out(&mut env, json!({ "changed": changed, "known": known }).to_string())
}

/// Keeps libvork's query cache in `path` (the app's cache folder), so the
/// next start asks vorkd only what changed since (ADR-0040).
#[no_mangle]
pub extern "system" fn Java_org_vork_contacts_Core_keepQueryCache<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, path: JString<'l>) {
    if let Ok(path) = env.get_string(&path) {
        libvork::keep_query_cache(std::path::PathBuf::from(String::from(path)));
    }
}
