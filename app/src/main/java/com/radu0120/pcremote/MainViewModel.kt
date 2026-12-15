package com.radu0120.pcremote

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

data class Toast(val id: Long, val text: String, val error: Boolean)

data class Ui(
    val pc: PcState? = null,
    val offline: Boolean = false,
    val clockOffset: Long = 0,            // server clock - phone clock, for the shutdown countdown
    val busyActions: Set<String> = emptySet(),
    val busyApps: Set<String> = emptySet(),
    val openRows: Set<String> = emptySet(),
    val logs: Map<String, String> = emptyMap(),   // app id -> log tail, for the rows showing their log
    val toasts: List<Toast> = emptyList(),
    val procs: ProcList? = null,                 // the Processes view's list, while it is open
    val procsError: String? = null,
    val quitting: Set<String> = emptySet(),       // process names being quit
    val settings: Settings = Settings(),
    val offer: Pc? = null,                        // a PC from a pcremote://add link, waiting for "Add"
)

/** Polls /api/state while the screen is visible (start/stop follow the activity's STARTED state). */
class MainViewModel : ViewModel() {
    private val _ui = MutableStateFlow(Ui(settings = Prefs.load().also { Api.baseUrl = it.current }))
    val ui: StateFlow<Ui> = _ui
    private var poll: Job? = null
    private val kick = Channel<Unit>(Channel.CONFLATED)
    private var toastId = 0L

    fun start() {
        if (procsOpen) pollProcesses()
        if (poll?.isActive == true) return
        poll = viewModelScope.launch {
            while (isActive) {
                refresh()
                val u = _ui.value
                val fast = u.pc?.apps?.any { it.state == "starting" } == true || u.pc?.actions?.any { it.busy } == true || u.busyActions.isNotEmpty()
                withTimeoutOrNull(if (fast) 1_500L else 4_000L) { kick.receive() }
            }
        }
    }

    fun stop() {
        poll?.cancel(); poll = null
        procPoll?.cancel(); procPoll = null      // resumed by start() if the view is still open
    }

    private fun refreshNow() { kick.trySend(Unit) }

    private suspend fun refresh() {
        val base = Api.baseUrl
        if (base.isEmpty()) return   // no PC added yet
        try {
            val pc = Api.state()
            val logs = _ui.value.logs.keys.associateWith { id -> runCatching { Api.log(id) }.getOrElse { it.message ?: "error" } }
            if (Api.baseUrl != base) return   // switched PC meanwhile: this answer is the old PC's
            // Merge: a log hidden while this request ran must stay hidden.
            _ui.update { u ->
                u.copy(pc = pc, offline = false, clockOffset = pc.serverTime - System.currentTimeMillis(),
                    logs = u.logs.mapValues { (id, old) -> logs[id] ?: old })
            }
        } catch (e: Exception) {
            if (Api.baseUrl == base) _ui.update { it.copy(offline = true) }
        }
    }

    // ---------- settings: theme, PCs ----------

    private fun setSettings(f: (Settings) -> Settings) {
        _ui.update { it.copy(settings = f(it.settings)) }
        Prefs.save(_ui.value.settings)
    }

    fun setTheme(key: String) = setSettings { it.copy(theme = key) }
    fun setMode(mode: String) = setSettings { it.copy(mode = mode) }

    fun switchPc(url: String) {
        if (url == Api.baseUrl) return
        setSettings { it.copy(current = url) }
        Api.baseUrl = url
        closeProcesses()
        // Everything shown belongs to the old PC.
        _ui.update { it.copy(pc = null, offline = false, busyActions = emptySet(), busyApps = emptySet(), openRows = emptySet(), logs = emptyMap()) }
        refreshNow()
    }

    /** Add (or rename) a PC and switch to it. Returns an error message, or null. */
    fun addPc(rawUrl: String, name: String? = null): String? {
        val url = normalizeUrl(rawUrl) ?: return "That isn't a web address"
        val n = name?.trim()?.takeIf { it.isNotEmpty() }?.take(40) ?: nameFromUrl(url)
        setSettings { s -> s.copy(pcs = s.pcs.filter { it.url != url } + Pc(n, url)) }
        switchPc(url)
        return null
    }

    fun removePc(url: String) {
        val s = _ui.value.settings
        setSettings { it.copy(pcs = it.pcs.filter { p -> p.url != url }) }
        if (s.current == url) switchPc(_ui.value.settings.pcs.firstOrNull()?.url ?: "")
    }

    /** From a pcremote://add link: ask first (any web page could send such a link). */
    fun offerPc(url: String?, name: String?) {
        val u = url?.let(::normalizeUrl) ?: return toast("That link has no PC address", error = true)
        _ui.update { it.copy(offer = Pc(name?.trim()?.takeIf { n -> n.isNotEmpty() }?.take(40) ?: nameFromUrl(u), u)) }
    }

    fun answerOffer(add: Boolean) {
        val o = _ui.value.offer ?: return
        _ui.update { it.copy(offer = null) }
        if (add) { addPc(o.url, o.name); toast("Added ${o.name}") }
    }

    fun toast(text: String, error: Boolean = false) {
        val t = Toast(++toastId, text, error)
        _ui.update { it.copy(toasts = it.toasts + t) }
        viewModelScope.launch {
            delay(if (error) 6_000 else 3_500)
            _ui.update { u -> u.copy(toasts = u.toasts.filter { it.id != t.id }) }
        }
    }

    fun runAction(id: String) {
        _ui.update { it.copy(busyActions = it.busyActions + id) }
        viewModelScope.launch {
            try {
                val r = Api.post("/api/actions/$id")
                toast(r.optString("output").ifEmpty { "Done" })
            } catch (e: Exception) {
                toast(e.message ?: "Failed", error = true)
            }
            _ui.update { it.copy(busyActions = it.busyActions - id) }
            refreshNow()
        }
    }

    fun appAction(id: String, verb: String) {   // start | stop
        _ui.update { it.copy(busyApps = it.busyApps + id) }
        viewModelScope.launch {
            try {
                Api.post("/api/apps/$id/$verb")
                if (verb == "stop") toast("${_ui.value.pc?.apps?.find { it.id == id }?.name ?: id} stopped")
            } catch (e: Exception) {
                toast(e.message ?: "Failed", error = true)
            }
            _ui.update { it.copy(busyApps = it.busyApps - id) }
            refreshNow()
        }
    }

    // ---------- Processes view: polled only while it is open ----------

    private var procPoll: Job? = null
    private var procsOpen = false

    fun openProcesses() { procsOpen = true; pollProcesses() }

    private fun pollProcesses() {
        if (procPoll?.isActive == true) return
        procPoll = viewModelScope.launch {
            while (isActive) {
                try {
                    val p = Api.processes()
                    _ui.update { it.copy(procs = p, procsError = null) }
                } catch (e: Exception) {
                    _ui.update { it.copy(procsError = e.message ?: "Can't load processes") }
                }
                delay(2_500)
            }
        }
    }

    fun closeProcesses() {
        procsOpen = false
        procPoll?.cancel(); procPoll = null
        _ui.update { it.copy(procs = null, procsError = null) }
    }

    fun quitProcess(name: String) {
        _ui.update { it.copy(quitting = it.quitting + name) }
        viewModelScope.launch {
            try {
                val r = Api.quitProcess(name)
                toast(r.optString("output").ifEmpty { "$name quit" })
            } catch (e: Exception) {
                toast(e.message ?: "Failed", error = true)
            }
            _ui.update { it.copy(quitting = it.quitting - name) }
            runCatching { Api.processes() }.onSuccess { p -> _ui.update { if (it.procs != null) it.copy(procs = p) else it } }
            refreshNow()
        }
    }

    fun toggleRow(id: String) = _ui.update { it.copy(openRows = if (id in it.openRows) it.openRows - id else it.openRows + id) }

    fun toggleLog(id: String) {
        if (id in _ui.value.logs) { _ui.update { it.copy(logs = it.logs - id) }; return }
        _ui.update { it.copy(logs = it.logs + (id to "…"), openRows = it.openRows + id) }
        viewModelScope.launch {
            val text = runCatching { Api.log(id) }.getOrElse { it.message ?: "error" }
            _ui.update { if (id in it.logs) it.copy(logs = it.logs + (id to text)) else it }
        }
    }
}
