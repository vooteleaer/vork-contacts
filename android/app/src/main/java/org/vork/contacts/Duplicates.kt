package org.vork.contacts

import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

/** The one a group is put together into, unless the user picks another: the one with most to say. */
fun Group.keep(): Contact = members.maxBy { it.values.size }

/**
 * Puts a group together: `keep` with `values`, the others' photos and
 * events moved to it, the others gone. An error, or "".
 */
suspend fun put(group: Group, keep: Contact, values: Map<String, String>): String {
    val others = JSONArray(group.members.filter { it != keep }.map { it.json() })
    val answer = JSONObject(core { Core.merge(keep.json().toString(), JSONObject(values).toString(), others.toString()) })
    return answer.optString("error")
}

/**
 * Contacts that are one person twice: sure ones (a number or an address in
 * common, names that agree) and maybe ones (only the full name the same).
 * The sure ones whose values don't disagree can be put together at once.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Duplicates(book: AddressBook, close: () -> Unit, open: (Contact) -> Unit) {
    val scope = rememberCoroutineScope()
    var opened by remember { mutableStateOf<Group?>(null) }
    var asking by remember { mutableStateOf(false) }
    var progress by remember { mutableStateOf<Pair<Int, Int>?>(null) }
    // Groups the user said are different people (until the app starts again).
    val apart = remember { mutableStateMapOf<String, Boolean>() }
    val key = { g: Group -> g.members.joinToString { "${it.ns}/${it.id}" } }
    val groups = book.groups.filter { g -> key(g) !in apart && g.members.all { book.writable(it.ns) } }
    val easy = groups.filter { it.sure && it.choices.isEmpty() }
    Scaffold(topBar = {
        TopAppBar(
            title = { Text("Same person twice") },
            navigationIcon = { IconButton(onClick = close) { Icon(Icons.AutoMirrored.Filled.ArrowBack, "Back") } },
        )
    }) { pad ->
        Column(Modifier.padding(pad).fillMaxSize()) {
            progress?.let { (done, all) ->
                LinearProgressIndicator(progress = { done.toFloat() / all }, modifier = Modifier.fillMaxWidth())
                Text("Putting together: $done of $all", style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(horizontal = 16.dp))
            }
            if (book.error.isNotEmpty()) Text(book.error, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(16.dp))
            LazyColumn(Modifier.fillMaxSize().padding(horizontal = 12.dp)) {
                if (easy.isNotEmpty()) item {
                    Card(Modifier.fillMaxWidth().padding(vertical = 8.dp)) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            Text("${easy.size} people are there more than once, with a number or an address in common and nothing that disagrees.", style = MaterialTheme.typography.bodyMedium)
                            Button(enabled = progress == null, onClick = { asking = true }) { Text("Put all ${easy.size} together") }
                        }
                    }
                }
                val (sure, maybe) = groups.partition { it.sure }
                if (sure.isNotEmpty()) item { Text("Sure: a number or an address in common", style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 12.dp, bottom = 4.dp)) }
                items(sure, key = key) { g -> GroupRow(g) { opened = g } }
                if (maybe.isNotEmpty()) item { Text("Maybe: only the name is the same", style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 16.dp, bottom = 4.dp)) }
                items(maybe, key = key) { g -> GroupRow(g) { opened = g } }
                if (groups.isEmpty() && !book.reading) item { Text("No one is here twice.", modifier = Modifier.padding(16.dp)) }
            }
        }
    }
    if (asking) {
        AlertDialog(
            onDismissRequest = { asking = false },
            title = { Text("Put ${easy.size} people together?") },
            text = { Text("Each becomes one contact with all their numbers and addresses; the photos they're in stay theirs. ${easy.sumOf { it.members.size - 1 }} contacts go.") },
            confirmButton = {
                Button(onClick = {
                    asking = false
                    scope.launch {
                        progress = 0 to easy.size
                        for ((i, g) in easy.withIndex()) {
                            val e = put(g, g.keep(), g.values)
                            if (e.isNotEmpty()) {
                                book.error = "${g.keep().name}: $e"
                                break
                            }
                            progress = i + 1 to easy.size
                        }
                        progress = null
                        book.changed()
                    }
                }) { Text("Put together") }
            },
            dismissButton = { TextButton(onClick = { asking = false }) { Text("Cancel") } },
        )
    }
    opened?.let { g ->
        Merge(g, dismiss = { opened = null }, different = {
            apart[key(g)] = true
            opened = null
        }) { keep, values ->
            opened = null
            scope.launch {
                val e = put(g, keep, values)
                if (e.isNotEmpty()) book.error = e
                g.members.filter { it != keep }.forEach { book.changed(gone = it) }
            }
        }
    }
}

@Composable
private fun GroupRow(g: Group, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Avatar(g.keep(), 44.dp)
        Column(Modifier.padding(start = 16.dp).weight(1f)) {
            Text(g.members.map { it.name }.distinct().joinToString(" / "), maxLines = 1, overflow = TextOverflow.Ellipsis)
            val more = if (g.choices.isEmpty()) "" else " · ${g.choices.size} to choose"
            Text("${g.members.size} contacts$more", style = MaterialTheme.typography.bodySmall)
        }
    }
}

/** One group: which contact stays, and the values they disagree on. */
@Composable
private fun Merge(g: Group, dismiss: () -> Unit, different: () -> Unit, done: (Contact, Map<String, String>) -> Unit) {
    var keep by remember { mutableStateOf(g.keep()) }
    val chosen = remember { mutableStateMapOf<String, String>().apply { g.choices.forEach { (k, v) -> put(k, v.first()) } } }
    AlertDialog(
        onDismissRequest = dismiss,
        title = { Text(if (g.sure) "One person?" else "The same person?") },
        text = {
            LazyColumn {
                item {
                    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        g.members.forEach { c ->
                            Column(Modifier.width(96.dp).clickable { keep = c }, horizontalAlignment = Alignment.CenterHorizontally) {
                                Avatar(c, 56.dp)
                                Text(c.name, style = MaterialTheme.typography.bodySmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
                                Text(listOf(c.get("phone"), c.get("email")).firstOrNull { it.isNotEmpty() } ?: c.ns, style = MaterialTheme.typography.labelSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                RadioButton(selected = keep == c, onClick = { keep = c })
                            }
                        }
                    }
                    Text("The one chosen stays (in ${keep.ns}), with everything the others say.", style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(vertical = 8.dp))
                }
                items(g.choices, key = { it.first }) { (k, values) ->
                    Column(Modifier.padding(vertical = 4.dp)) {
                        Text(FIELD_NAMES[k] ?: k, style = MaterialTheme.typography.titleSmall)
                        values.forEach { v ->
                            Row(Modifier.fillMaxWidth().clickable { chosen[k] = v }, verticalAlignment = Alignment.CenterVertically) {
                                RadioButton(selected = chosen[k] == v, onClick = { chosen[k] = v })
                                Text(v)
                            }
                        }
                    }
                }
            }
        },
        confirmButton = { Button(onClick = { done(keep, g.values + chosen) }) { Text("Put together") } },
        dismissButton = {
            Row {
                TextButton(onClick = different) { Text("Different people") }
                TextButton(onClick = dismiss) { Text("Cancel") }
            }
        },
    )
}
