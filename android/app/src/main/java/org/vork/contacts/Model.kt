package org.vork.contacts

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.LruCache
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** A library this app may use. */
data class Lib(val name: String, val writable: Boolean)

/** A contact, as the core describes it: its values by key (`phone:work`, `given`). */
data class Contact(
    val ns: String,
    val id: String?,
    val values: Map<String, String>,
    val picture: String?,
    val name: String,
    val summary: String,
    val initials: String,
) {
    fun get(key: String) = values[key].orEmpty()

    /** Values of a labelled kind (`phone`, `email`, `address`): (label, value), the unlabelled first. */
    fun multi(kind: String): List<Pair<String, String>> = values.entries
        .mapNotNull { (k, v) -> if (k == kind) "" to v else if (k.startsWith("$kind:")) k.substringAfter(':') to v else null }
        .sortedWith(compareBy({ it.first.isNotEmpty() }, { it.first }))

    fun json(): JSONObject = JSONObject().put("ns", ns).put("id", id ?: JSONObject.NULL).put("values", JSONObject(values)).put("picture", picture ?: JSONObject.NULL)

    /** A search: every word somewhere in its values. */
    fun matches(search: String): Boolean {
        val text = values.values.joinToString(" ").lowercase()
        return search.split(' ').filter { it.isNotBlank() }.all { text.contains(it.lowercase()) }
    }

    companion object {
        fun of(j: JSONObject): Contact {
            val v = j.optJSONObject("values") ?: JSONObject()
            return Contact(
                ns = j.getString("ns"),
                id = if (j.isNull("id")) null else j.getString("id"),
                values = v.keys().asSequence().associateWith { v.getString(it) },
                picture = if (j.isNull("picture")) null else j.optString("picture").ifEmpty { null },
                name = j.optString("name"),
                summary = j.optString("summary"),
                initials = j.optString("initials"),
            )
        }

        fun list(answer: String): Result<List<Contact>> = runCatching {
            if (answer.trimStart().startsWith("{")) error(JSONObject(answer).optString("error"))
            val a = JSONArray(answer)
            (0 until a.length()).map { of(a.getJSONObject(it)) }
        }

        /** A new contact in `ns`. */
        fun new(ns: String) = Contact(ns, null, emptyMap(), null, "", "", "")
    }
}

/** A record pointing at a contact: a photo they're in, an event they're at. */
data class Related(val ns: String, val id: String, val kind: String, val title: String, val whenAt: String, val photo: Boolean) {
    companion object {
        fun list(answer: String): List<Related> = runCatching {
            val a = JSONArray(answer)
            (0 until a.length()).map { a.getJSONObject(it) }.map { Related(it.getString("ns"), it.getString("id"), it.optString("kind"), it.optString("title"), it.optString("when"), it.optBoolean("photo")) }
        }.getOrDefault(emptyList())
    }
}

/** Contacts found to be one person, and what they'd be put together. */
data class Group(val sure: Boolean, val members: List<Contact>, val values: Map<String, String>, val choices: List<Pair<String, List<String>>>) {
    companion object {
        fun list(answer: String): Result<List<Group>> = runCatching {
            if (answer.trimStart().startsWith("{")) error(JSONObject(answer).optString("error"))
            val a = JSONArray(answer)
            (0 until a.length()).map { a.getJSONObject(it) }.map { g ->
                val m = g.getJSONArray("members")
                val v = g.getJSONObject("values")
                val ch = g.getJSONArray("choices")
                Group(
                    g.optBoolean("sure"),
                    (0 until m.length()).map { Contact.of(m.getJSONObject(it)) },
                    v.keys().asSequence().associateWith { v.getString(it) },
                    (0 until ch.length()).map { ch.getJSONObject(it) }.map { c -> c.getString("key") to c.getJSONArray("values").let { vs -> (0 until vs.length()).map { vs.getString(it) } } },
                )
            }
        }
    }
}

/** What the card calls a key. */
val FIELD_NAMES = linkedMapOf(
    "name" to "Name", "given" to "First name", "family" to "Last name", "org" to "Organisation",
    "role" to "Role", "birthday" to "Birthday", "url" to "Website", "lxmf" to "LXMF address", "note" to "Note",
)
val KINDS = linkedMapOf("phone" to "Phone", "email" to "Email", "address" to "Address")

/**
 * Pictures (profile pictures, photos' thumbnails) read through the core,
 * kept in memory while there's room: a list scrolled back is there at once.
 */
object Pictures {
    private val cache = object : LruCache<String, Bitmap>((Runtime.getRuntime().maxMemory() / 1024 / 8).toInt()) {
        override fun sizeOf(key: String, value: Bitmap): Int = value.byteCount / 1024
    }
    /** Contacts known to have no picture (not asked again until reloaded). */
    private val none = HashSet<String>()

    @OptIn(ExperimentalCoroutinesApi::class)
    private val reads = Dispatchers.IO.limitedParallelism(3)

    private fun key(c: Contact, side: Int) = "${c.ns}/${c.id}/${c.picture}/${c.get("photo")}@$side"

    fun cached(c: Contact, side: Int): Bitmap? = cache.get(key(c, side))

    suspend fun of(c: Contact, side: Int): Bitmap? {
        if (c.id == null) return null
        // Only contacts with a picture of their own or a profile photo have one.
        if (c.picture == null && c.get("photo").isEmpty()) return null
        val key = key(c, side)
        cache.get(key)?.let { return it }
        if (key in none) return null
        val bytes = withContext(reads) { Core.picture(c.json().toString(), side) }
        val bitmap = bytes?.let { withContext(Dispatchers.Default) { BitmapFactory.decodeByteArray(it, 0, it.size) } }
        if (bitmap == null) none += key else cache.put(key, bitmap)
        return bitmap
    }

    suspend fun thumbnail(ns: String, id: String, side: Int): Bitmap? {
        val key = "thumb:$ns/$id@$side"
        cache.get(key)?.let { return it }
        val bytes = withContext(reads) { Core.thumbnail(ns, id, side) } ?: return null
        val bitmap = withContext(Dispatchers.Default) { BitmapFactory.decodeByteArray(bytes, 0, bytes.size) } ?: return null
        cache.put(key, bitmap)
        return bitmap
    }

    /** A contact's picture changed: shown again. */
    fun forget(c: Contact) {
        none.removeAll { it.startsWith("${c.ns}/${c.id}/") }
        cache.snapshot().keys.filter { it.startsWith("${c.ns}/${c.id}/") }.forEach { cache.remove(it) }
    }
}
