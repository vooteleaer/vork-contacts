package org.vork.contacts

import android.content.Intent
import android.graphics.Bitmap
import android.net.Uri
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Call
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Email
import androidx.compose.material.icons.filled.Place
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import org.json.JSONObject

/**
 * One contact: their picture and values, what they're in (photos, any of
 * which can be their profile picture), editing them.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Card(book: AddressBook, contact: Contact, editing: Boolean, close: () -> Unit, edit: (Boolean) -> Unit, saved: (Contact) -> Unit) {
    val scope = rememberCoroutineScope()
    var deleting by remember { mutableStateOf(false) }
    val writable = book.writable(contact.ns)
    Scaffold(topBar = {
        TopAppBar(
            title = { Text(if (contact.id == null) "New contact" else if (editing) "Edit" else "") },
            navigationIcon = {
                IconButton(onClick = { if (editing && contact.id != null) edit(false) else close() }) {
                    if (editing) Icon(Icons.Filled.Close, "Cancel") else Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back")
                }
            },
            actions = {
                if (!editing && writable) {
                    IconButton(onClick = { edit(true) }) { Icon(Icons.Filled.Edit, "Edit") }
                    IconButton(onClick = { deleting = true }) { Icon(Icons.Filled.Delete, "Delete") }
                }
            },
        )
    }) { pad ->
        Box(Modifier.padding(pad).fillMaxSize()) {
            if (editing) Editor(book, contact, saved) else Viewer(book, contact)
        }
    }
    if (deleting) {
        AlertDialog(
            onDismissRequest = { deleting = false },
            title = { Text("Delete ${contact.name}?") },
            text = { Text("From ${contact.ns}, on every device. Photos they're in stay.") },
            confirmButton = {
                Button(onClick = {
                    deleting = false
                    scope.launch {
                        val e = core { Core.delete(contact.json().toString()) }
                        // Gone already (deleted here a moment ago, or on another device): gone.
                        if (e.isEmpty() || e.contains("no such record")) {
                            book.changed(gone = contact)
                            close()
                        } else book.error = e
                    }
                }) { Text("Delete") }
            },
            dismissButton = { TextButton(onClick = { deleting = false }) { Text("Cancel") } },
        )
    }
}

@Composable
private fun Viewer(book: AddressBook, c: Contact) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val related by produceState(emptyList<Related>(), c.id) { value = c.id?.let { id -> Related.list(core { Core.related(id) }) }.orEmpty() }
    val photos = related.filter { it.photo }
    var choosing by remember { mutableStateOf<Related?>(null) }
    LazyColumn(Modifier.fillMaxSize().padding(horizontal = 20.dp)) {
        item {
            Column(Modifier.fillMaxWidth().padding(vertical = 16.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                Avatar(c, 120.dp)
                Text(c.name, style = MaterialTheme.typography.headlineSmall, modifier = Modifier.padding(top = 12.dp))
                listOf(c.get("role"), c.get("org")).filter { it.isNotEmpty() }.joinToString(", ").takeIf { it.isNotEmpty() }?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
                Text(if (c.ns == "me") "In your own address book" else "In ${c.ns}", style = MaterialTheme.typography.bodySmall)
            }
        }
        for ((kind, title) in KINDS) {
            val items = c.multi(kind)
            if (items.isEmpty()) continue
            items(items, key = { "$kind:${it.first}" }) { (label, value) ->
                val open = when (kind) {
                    "phone" -> Intent(Intent.ACTION_DIAL, Uri.parse("tel:${value.filter { it.isDigit() || it == '+' }}"))
                    "email" -> Intent(Intent.ACTION_SENDTO, Uri.parse("mailto:$value"))
                    else -> Intent(Intent.ACTION_VIEW, Uri.parse("geo:0,0?q=${Uri.encode(value)}"))
                }
                Row(Modifier.fillMaxWidth().clickable { runCatching { context.startActivity(open) } }.padding(vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                    Icon(when (kind) { "phone" -> Icons.Filled.Call; "email" -> Icons.Filled.Email; else -> Icons.Filled.Place }, title, Modifier.padding(end = 16.dp))
                    Column {
                        Text(value)
                        Text(label.ifEmpty { if (kind == "phone") "mobile" else title.lowercase() }, style = MaterialTheme.typography.bodySmall)
                    }
                }
            }
        }
        for ((key, title) in FIELD_NAMES) {
            if (key in listOf("name", "given", "family", "org", "role")) continue
            val v = c.get(key)
            if (v.isEmpty()) continue
            item(key = key) {
                // An LXMF address is to be copied (into Sideband, NomadNet, MeshChat).
                val copy = Modifier.clickable(enabled = key == "lxmf") {
                    val clip = context.getSystemService(android.content.ClipboardManager::class.java)
                    clip?.setPrimaryClip(android.content.ClipData.newPlainText("LXMF address", v))
                    android.widget.Toast.makeText(context, "LXMF address copied", android.widget.Toast.LENGTH_SHORT).show()
                }
                Column(Modifier.fillMaxWidth().then(copy).padding(vertical = 8.dp)) {
                    Text(title, style = MaterialTheme.typography.bodySmall)
                    Text(v, fontFamily = if (key == "lxmf") androidx.compose.ui.text.font.FontFamily.Monospace else null)
                }
            }
        }
        if (photos.isNotEmpty()) {
            item {
                Text("Photos (${photos.size})", style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 16.dp, bottom = 4.dp))
                if (book.writable(c.ns)) Text("Touch one to make it their picture.", style = MaterialTheme.typography.bodySmall)
            }
            // A grid in a list: rows of four.
            items(photos.chunked(4), key = { row -> row.first().let { "photo:${it.ns}/${it.id}" } }) { row ->
                Row(Modifier.fillMaxWidth().padding(vertical = 2.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    row.forEach { r -> Thumb(r, Modifier.weight(1f).clickable(enabled = book.writable(c.ns)) { choosing = r }) }
                    repeat(4 - row.size) { Box(Modifier.weight(1f)) }
                }
            }
        }
        item { Box(Modifier.padding(32.dp)) }
    }
    choosing?.let { r ->
        AlertDialog(
            onDismissRequest = { choosing = null },
            title = { Text("Their picture?") },
            text = {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Thumb(r, Modifier.width(200.dp))
                    Text("${c.name}'s face on it becomes their picture: here, in Photos and in the phone's Contacts.", modifier = Modifier.padding(top = 12.dp))
                }
            },
            confirmButton = {
                Button(onClick = {
                    choosing = null
                    scope.launch {
                        val e = core { Core.setProfilePhoto(c.json().toString(), r.ns, r.id) }
                        if (e.isEmpty()) {
                            Pictures.forget(c)
                            book.changed()
                        } else book.error = e
                    }
                }) { Text("Make it their picture") }
            },
            dismissButton = { TextButton(onClick = { choosing = null }) { Text("Cancel") } },
        )
    }
}

@Composable
private fun Thumb(r: Related, modifier: Modifier) {
    val bitmap by produceState<Bitmap?>(null, r.ns, r.id) { value = Pictures.thumbnail(r.ns, r.id, 256) }
    Box(modifier.aspectRatio(1f).clip(RoundedCornerShape(6.dp))) {
        bitmap?.let { Image(it.asImageBitmap(), r.title, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize()) }
    }
}

/** Editing a contact (or making one): its names, numbers, addresses, the rest. */
@Composable
private fun Editor(book: AddressBook, c: Contact, saved: (Contact) -> Unit) {
    val scope = rememberCoroutineScope()
    val single = remember(c) { mutableStateListOf<Pair<String, String>>().apply { FIELD_NAMES.keys.forEach { add(it to c.get(it)) } } }
    val multi = remember(c) { KINDS.keys.associateWith { k -> mutableStateListOf<Pair<String, String>>().apply { addAll(c.multi(k)) } } }
    var library by remember(c) { mutableStateOf(c.ns) }
    var busy by remember { mutableStateOf(false) }
    LazyColumn(Modifier.fillMaxSize().padding(horizontal = 20.dp).imePadding()) {
        if (c.id == null) {
            val writable = book.libraries.filter { it.writable }
            if (writable.size > 1) item {
                Text("Into library", style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 8.dp))
                writable.forEach { l ->
                    Row(Modifier.fillMaxWidth().clickable { library = l.name }, verticalAlignment = Alignment.CenterVertically) {
                        RadioButton(selected = library == l.name, onClick = { library = l.name })
                        Text(if (l.name == "me") "me (your own)" else l.name)
                    }
                }
            }
        }
        items(single.size, key = { "s:${single[it].first}" }) { i ->
            val (key, v) = single[i]
            // An LXMF address: 32 hex digits (pasted with <> or spaces round it, those go).
            val lxmfBad = key == "lxmf" && v.isNotBlank() && !Regex("[0-9a-fA-F]{32}").matches(v.trim().trim('<', '>'))
            OutlinedTextField(
                value = v, onValueChange = { single[i] = key to it }, label = { Text(FIELD_NAMES[key] ?: key) }, singleLine = key != "note" && key != "address",
                isError = lxmfBad, supportingText = if (lxmfBad) { { Text("32 hex digits, as Sideband or NomadNet shows it") } } else null,
                modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
            )
        }
        for ((kind, title) in KINDS) {
            val list = multi.getValue(kind)
            item(key = "h:$kind") { Text(title, style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 16.dp)) }
            items(list.size, key = { "m:$kind:$it" }) { i ->
                Row(verticalAlignment = Alignment.CenterVertically) {
                    OutlinedTextField(value = list[i].first, onValueChange = { list[i] = it to list[i].second }, label = { Text("Label") }, singleLine = true, modifier = Modifier.weight(0.35f).padding(end = 6.dp))
                    OutlinedTextField(value = list[i].second, onValueChange = { list[i] = list[i].first to it }, label = { Text(title) }, singleLine = kind != "address", modifier = Modifier.weight(0.65f))
                    IconButton(onClick = { list.removeAt(i) }) { Icon(Icons.Filled.Close, "Remove") }
                }
            }
            item(key = "add:$kind") { TextButton(onClick = { list.add("" to "") }) { Icon(Icons.Filled.Add, null); Text(" Add ${title.lowercase()}") } }
        }
        item {
            Button(enabled = !busy, onClick = {
                busy = true
                // Keys this app doesn't edit (vork:node, photo, an app's own) stay as they were.
                val values = c.values.filterKeys { k -> k !in FIELD_NAMES && KINDS.keys.none { k == it || k.startsWith("$it:") } }.toMutableMap()
                single.forEach { (k, v) -> if (v.isNotBlank()) values[k] = if (k == "lxmf") v.trim().trim('<', '>').lowercase() else v.trim() }
                for ((kind, list) in multi) {
                    val used = HashSet<String>()
                    list.filter { it.second.isNotBlank() }.forEach { (label0, v) ->
                        val label = label0.trim().lowercase().replace(' ', '-').replace(':', '-')
                        var key = if (label.isEmpty()) kind else "$kind:$label"
                        var n = 2
                        while (!used.add(key)) key = "$kind:${label.ifEmpty { "other" }}${n++}"
                        values[key] = v.trim()
                    }
                }
                val now = c.copy(ns = library, values = values)
                scope.launch {
                    val answer = JSONObject(core { Core.save(now.json().toString(), if (c.id == null) "null" else c.json().toString()) })
                    busy = false
                    if (answer.has("error")) book.error = answer.getString("error") else saved(Contact.of(answer))
                }
            }, modifier = Modifier.fillMaxWidth().padding(vertical = 24.dp)) { Text("Save") }
        }
    }
}
