package org.vork.contacts

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * The contacts core (Rust, `android/jni`), the same as the GTK front end and
 * the vØrk storage app's sync to Android's Contacts use. Every call blocks:
 * call it off the main thread. Answers are JSON; errors are a string, ""
 * when fine, or `{"error"}`.
 */
object Core {
    init {
        System.loadLibrary("vork_contacts")
    }

    /** `storage`: the class whose static `connect()` gives connections. */
    external fun init(storage: Class<*>)
    /** Keeps the query cache in [path] across starts (ADR-0040). */
    external fun keepQueryCache(path: String)
    /** The libraries holding contacts this app may use: `[{name, writable}]`, or `{"error"}`. */
    external fun libraries(): String
    /** The contacts in `libraries` (a JSON array), by name: `[{ns, id, values, picture, name, summary, initials}]`. */
    external fun contacts(libraries: String): String
    /** Saves a contact (`before`: as it was, or "null"): it as saved, or `{"error"}`. */
    external fun save(contact: String, before: String): String
    external fun delete(contact: String): String
    /** A contact's profile picture, `side` pixels square (JPEG), or null. */
    external fun picture(contact: String, side: Int): ByteArray?
    /** What points at contact `id`: photos they're in, events they're at. */
    external fun related(id: String): String
    /** A photo's small picture, `side` pixels square (JPEG), or null. */
    external fun thumbnail(ns: String, id: String, side: Int): ByteArray?
    /** Makes photo `id` (in `ns`) the contact's profile photo: "" when fine. */
    external fun setProfilePhoto(contact: String, ns: String, id: String): String
    /** The contacts in `libraries` that are one person: `[{sure, members, values, choices}]`. */
    external fun duplicates(libraries: String): String
    /** Puts contacts together into `keep` with `values`; `others` go. It as saved, or `{"error"}`. */
    external fun merge(keep: String, values: String, others: String): String
    /** `{library: change count}`: reload when they differ. */
    external fun changeCounts(libraries: String): String
    /** Waits (at most `timeoutMs`) until a library in `known` changes: `{changed, known}`. */
    external fun waitChange(known: String, timeoutMs: Long): String
}

suspend fun <T> core(work: () -> T): T = withContext(Dispatchers.IO) { work() }
