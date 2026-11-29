package org.vork.contacts

import android.content.Context
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Menu
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            val dark = isSystemInDarkTheme()
            val colors = when {
                Build.VERSION.SDK_INT >= 31 && dark -> dynamicDarkColorScheme(this)
                Build.VERSION.SDK_INT >= 31 -> dynamicLightColorScheme(this)
                dark -> darkColorScheme()
                else -> lightColorScheme()
            }
            MaterialTheme(colorScheme = colors) {
                Surface(Modifier.fillMaxSize()) { App() }
            }
        }
    }
}

/**
 * What the app shows: the libraries holding contacts it may use (each shown
 * or not), their contacts, and how many of them are one person twice.
 */
class AddressBook(val context: Context) {
    var libraries by mutableStateOf<List<Lib>>(emptyList())
    val hidden = mutableStateListOf<String>().apply { addAll(prefs().getStringSet("hidden", emptySet())!!) }
    var contacts by mutableStateOf<List<Contact>>(emptyList())
    var groups by mutableStateOf<List<Group>>(emptyList())
    var reading by mutableStateOf(false)
    var error by mutableStateOf("")
    /** Bumped by a change made here: the app reads again (not a screen, which may be gone by then). */
    var changes by mutableStateOf(0)
        private set

    /** A change made here: shown at once where it can be, then read again. */
    fun changed(gone: Contact? = null) {
        if (gone != null) {
            contacts = contacts.filterNot { it.ns == gone.ns && it.id == gone.id }
            groups = groups.filterNot { g -> g.members.any { it.ns == gone.ns && it.id == gone.id } }
        }
        changes++
    }
    private var counts = ""

    private fun prefs() = context.getSharedPreferences("contacts", Context.MODE_PRIVATE)

    val shown: List<String> get() = libraries.map { it.name }.filter { it !in hidden }

    fun writable(ns: String) = libraries.any { it.name == ns && it.writable }

    fun toggle(name: String) {
        if (name in hidden) hidden.remove(name) else hidden.add(name)
        prefs().edit().putStringSet("hidden", hidden.toSet()).apply()
    }

    suspend fun load() {
        reading = true
        val answer = core { Core.libraries() }
        if (answer.trimStart().startsWith("{")) {
            error = JSONObject(answer).optString("error")
            reading = false
            return
        }
        error = ""
        val a = JSONArray(answer)
        libraries = (0 until a.length()).map { a.getJSONObject(it) }.map { Lib(it.getString("name"), it.optBoolean("writable")) }
        val names = JSONArray(shown).toString()
        Contact.list(core { Core.contacts(names) }).onSuccess { contacts = it }.onFailure { error = it.message ?: "" }
        groups = Group.list(core { Core.duplicates(names) }).getOrDefault(emptyList())
        counts = core { Core.changeCounts(names) }
        reading = false
    }

    /** What to wait on: the libraries shown, with their counts in `known` (the last wait's), else from the read. */
    fun watching(known: JSONObject): String {
        val read = JSONObject(counts.ifEmpty { "{}" })
        val w = JSONObject()
        for (ns in shown) {
            if (known.has(ns)) w.put(ns, known.getLong(ns)) else if (read.has(ns)) w.put(ns, read.getLong(ns))
        }
        return w.toString()
    }
}

sealed interface Screen {
    data object List : Screen
    data class Card(val contact: Contact, val editing: Boolean = false) : Screen
    data object Duplicates : Screen
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun App() {
    val context = androidx.compose.ui.platform.LocalContext.current
    val scope = rememberCoroutineScope()
    val book = remember { AddressBook(context) }
    var screen by remember { mutableStateOf<Screen>(Screen.List) }
    var reloads by remember { mutableStateOf(0) }
    val drawer = rememberDrawerState(DrawerValue.Closed)
    val letIn = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { reloads++ }

    LaunchedEffect(reloads, book.hidden.size, book.changes) { book.load() }
    // Changes from elsewhere (another device, the phone's own Contacts): read again.
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(Unit) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            var known = JSONObject()
            while (true) {
                val answer = JSONObject(core { Core.waitChange(book.watching(known), 60_000) })
                known = answer.optJSONObject("known") ?: JSONObject()
                if (answer.optBoolean("changed") && VorkStorage.problem == null) {
                    snapshotFlow { book.reading }.first { !it }
                    book.load()
                }
            }
        }
    }

    when (val s = screen) {
        is Screen.Card -> {
            BackHandler { screen = Screen.List }
            // The contact as read now (another device may have changed it).
            val now = book.contacts.firstOrNull { it.ns == s.contact.ns && it.id != null && it.id == s.contact.id } ?: s.contact
            Card(book, now, s.editing, close = { screen = Screen.List }, edit = { screen = s.copy(editing = it) }, saved = { c ->
                screen = Screen.Card(c)
                book.changed()
            })
            return
        }
        Screen.Duplicates -> {
            BackHandler { screen = Screen.List }
            Duplicates(book, close = { screen = Screen.List }, open = { screen = Screen.Card(it) })
            return
        }
        Screen.List -> {}
    }

    var search by remember { mutableStateOf("") }
    ModalNavigationDrawer(drawerState = drawer, drawerContent = {
        ModalDrawerSheet { Drawer(book, letIn = { letIn.launch(VorkStorage.letIn()) }) }
    }) {
        Scaffold(
            topBar = {
                TopAppBar(
                    title = {
                        TextField(
                            value = search, onValueChange = { search = it }, singleLine = true,
                            placeholder = { Text("Search ${book.contacts.size} contacts") },
                            leadingIcon = { Icon(Icons.Filled.Search, null) },
                            trailingIcon = { if (search.isNotEmpty()) IconButton(onClick = { search = "" }) { Icon(Icons.Filled.Close, "Clear") } },
                            colors = TextFieldDefaults.colors(focusedContainerColor = MaterialTheme.colorScheme.surface, unfocusedContainerColor = MaterialTheme.colorScheme.surface),
                            modifier = Modifier.fillMaxWidth(),
                        )
                    },
                    navigationIcon = { IconButton(onClick = { scope.launch { drawer.open() } }) { Icon(Icons.Filled.Menu, "Libraries") } },
                    actions = { IconButton(onClick = { reloads++ }) { Icon(Icons.Filled.Refresh, "Read again") } },
                )
            },
            floatingActionButton = {
                val into = book.libraries.firstOrNull { it.writable && it.name !in book.hidden }?.name
                if (into != null) FloatingActionButton(onClick = { screen = Screen.Card(Contact.new(into), editing = true) }) { Icon(Icons.Filled.Add, "New contact") }
            },
        ) { pad ->
            Column(Modifier.padding(pad).fillMaxSize()) {
                if (book.reading) LinearProgressIndicator(Modifier.fillMaxWidth())
                if (VorkStorage.problem != null) {
                    Problem(VorkStorage.problem!!, letIn = { letIn.launch(VorkStorage.letIn()) }, retry = { reloads++ })
                    return@Column
                }
                if (book.error.isNotEmpty()) Text(book.error, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(16.dp))
                if (book.libraries.isEmpty() && !book.reading) {
                    Column(Modifier.padding(24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        Text("No address book here yet", style = MaterialTheme.typography.titleMedium)
                        Text("Choose the libraries holding your contacts (in vØrk storage), and let Contacts change them.")
                        Button(onClick = { letIn.launch(VorkStorage.letIn()) }) { Text("Choose libraries…") }
                    }
                    return@Column
                }
                val dupes = book.groups.size
                if (dupes > 0 && search.isEmpty()) {
                    Row(
                        Modifier.fillMaxWidth().clickable { screen = Screen.Duplicates }.background(MaterialTheme.colorScheme.secondaryContainer).padding(horizontal = 16.dp, vertical = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        BadgedBox(badge = { Badge { Text("$dupes") } }) { Text("Same person twice", style = MaterialTheme.typography.titleSmall) }
                        Text(
                            "  ${book.groups.sumOf { it.members.size - 1 }} contacts to put together",
                            style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(start = 16.dp),
                        )
                    }
                }
                val list = if (search.isBlank()) book.contacts else book.contacts.filter { it.matches(search) }
                LazyColumn(Modifier.fillMaxSize()) {
                    items(list, key = { "${it.ns}/${it.id}" }) { c ->
                        Row(Modifier.fillMaxWidth().clickable { screen = Screen.Card(c) }.padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                            Avatar(c, 44.dp)
                            Column(Modifier.padding(start = 16.dp).weight(1f)) {
                                Text(c.name, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                val under = listOf(c.summary, if (book.shown.size > 1) c.ns else "").filter { it.isNotEmpty() }.joinToString(" · ")
                                if (under.isNotEmpty()) Text(under, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                        }
                    }
                }
            }
        }
    }
}

/** A contact's picture, round: their own or cut from a photo, else their initials. */
@Composable
fun Avatar(c: Contact, size: Dp) {
    val px = if (size > 64.dp) 384 else 128
    val picture by produceState(Pictures.cached(c, px), c) { value = Pictures.of(c, px) }
    Box(Modifier.size(size).clip(CircleShape).background(MaterialTheme.colorScheme.secondaryContainer), contentAlignment = Alignment.Center) {
        val p = picture
        if (p != null) {
            androidx.compose.foundation.Image(p.asImageBitmap(), c.name, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize())
        } else {
            Text(c.initials.ifEmpty { "?" }, color = MaterialTheme.colorScheme.onSecondaryContainer, style = if (size > 64.dp) MaterialTheme.typography.headlineLarge else MaterialTheme.typography.titleMedium)
        }
    }
}

/** vØrk storage can't be used yet: why, and what to do. */
@Composable
fun Problem(p: VorkStorage.Problem, letIn: () -> Unit, retry: () -> Unit) {
    val context = androidx.compose.ui.platform.LocalContext.current
    Column(Modifier.fillMaxSize().padding(24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        when (p) {
            VorkStorage.Problem.NOT_INSTALLED -> {
                Text("vØrk storage isn't installed", style = MaterialTheme.typography.titleMedium)
                Text("Contacts shows the people in your vØrk storage libraries. Install the vØrk storage app (from the vork-installers library) first.")
            }
            VorkStorage.Problem.NOT_LET_IN -> {
                Text("Let Contacts use vØrk storage", style = MaterialTheme.typography.titleMedium)
                Text("vØrk storage asks which of your libraries Contacts may see, and whether it may change them.")
                Button(onClick = letIn) { Text("Choose libraries…") }
            }
            VorkStorage.Problem.NOT_RUNNING -> {
                Text("vØrk storage isn't running", style = MaterialTheme.typography.titleMedium)
                Text("Open vØrk storage: it starts once vØrk is up.")
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    VorkStorage.open(context)?.let { i -> OutlinedButton(onClick = { context.startActivity(i) }) { Text("Open vØrk storage") } }
                    Button(onClick = retry) { Text("Try again") }
                }
            }
        }
    }
}

/** The libraries, each a toggle. */
@Composable
fun Drawer(book: AddressBook, letIn: () -> Unit) {
    LazyColumn(Modifier.padding(vertical = 8.dp)) {
        item { Text("Libraries", style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(start = 16.dp, top = 8.dp, bottom = 4.dp)) }
        items(book.libraries, key = { it.name }) { l ->
            val count = book.contacts.count { it.ns == l.name }
            Row(Modifier.fillMaxWidth().clickable { book.toggle(l.name) }.padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Checkbox(checked = l.name !in book.hidden, onCheckedChange = { book.toggle(l.name) })
                Column {
                    Text(if (l.name == "me") "me (your own)" else l.name)
                    val access = if (l.writable) "read and write" else "read only"
                    Text(if (l.name in book.hidden) access else "$access · $count contact(s)", style = MaterialTheme.typography.bodySmall)
                }
            }
        }
        item {
            HorizontalDivider(Modifier.padding(vertical = 8.dp))
            Text("Contacts sees only the libraries vØrk storage let it in to. The phone's own Contacts show them too (vØrk storage's sync).", style = MaterialTheme.typography.bodySmall, modifier = Modifier.padding(horizontal = 16.dp))
            Box(Modifier.padding(16.dp)) { TextButton(onClick = letIn) { Text("Choose libraries…") } }
        }
    }
}
