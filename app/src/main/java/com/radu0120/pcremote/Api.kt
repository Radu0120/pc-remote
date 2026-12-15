package com.radu0120.pcremote

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

// The PC's server (web/server) over the tailnet. Tailscale must be on. The server tells devices apart by their
// tailnet IP, so control vs. view-only is decided there, not here. PCs are added in Settings (Prefs.kt).
// A fresh install starts with none, unless the build sets pcremote.defaultUrl in local.properties.
val DEFAULT_URL: String = BuildConfig.DEFAULT_URL

class ApiException(message: String) : Exception(message)

data class SystemInfo(val host: String, val cpu: Int?, val memUsed: Long, val memTotal: Long, val uptimeSec: Long)

data class AppInfo(
    val id: String, val name: String, val description: String, val group: String, val port: Int,
    val remoteUrl: String?, val canStart: Boolean, val canStop: Boolean,
    val state: String,              // running | starting | failed | stopped
    val processes: List<String>,
)

data class ActionInfo(
    val id: String, val name: String, val kind: String, val icon: String,
    val confirm: String?,           // hold | tap | null
    val effect: String?,            // shutdown | restart | cancel | null
    val hint: String, val running: Boolean?, val busy: Boolean,
)

data class Pending(val kind: String, val at: Long)

data class PcState(
    val apps: List<AppInfo>, val actions: List<ActionInfo>, val pending: Pending?,
    val system: SystemInfo, val canControl: Boolean, val serverTime: Long,
)

data class ProcInfo(
    val name: String, val count: Int,
    val mem: Long?,                 // private working set, bytes (Task Manager's Memory); null = not readable
    val cpu: Double?,               // % of the whole PC since the previous poll
    val canQuit: Boolean, val why: String?,
)

data class ProcList(val processes: List<ProcInfo>, val memUsed: Long, val memTotal: Long)

private fun JSONObject.str(k: String): String? = if (isNull(k)) null else getString(k)
private fun JSONObject.bool(k: String): Boolean? = if (isNull(k)) null else getBoolean(k)
private fun <T> JSONArray.map(f: (JSONObject) -> T): List<T> = List(length()) { f(getJSONObject(it)) }

fun parseState(j: JSONObject): PcState {
    val s = j.getJSONObject("system")
    return PcState(
        apps = j.getJSONArray("apps").map { a ->
            AppInfo(
                id = a.getString("id"), name = a.getString("name"), description = a.optString("description"),
                group = a.optString("group", "Apps"), port = a.getInt("port"), remoteUrl = a.str("remoteUrl"),
                canStart = a.getBoolean("canStart"), canStop = a.getBoolean("canStop"), state = a.getString("state"),
                processes = a.getJSONArray("processes").let { p -> List(p.length()) { p.getString(it) } },
            )
        },
        actions = j.getJSONArray("actions").map { a ->
            ActionInfo(
                id = a.getString("id"), name = a.getString("name"), kind = a.getString("kind"),
                icon = a.optString("icon", "x"), confirm = a.str("confirm"), effect = a.str("effect"),
                hint = a.optString("hint"), running = a.bool("running"), busy = a.optBoolean("busy"),
            )
        },
        pending = if (j.isNull("pending")) null else j.getJSONObject("pending").let { Pending(it.getString("kind"), it.getLong("at")) },
        system = SystemInfo(
            host = s.optString("host"), cpu = if (s.isNull("cpu")) null else s.getInt("cpu"),
            memUsed = s.getLong("memUsed"), memTotal = s.getLong("memTotal"), uptimeSec = s.getLong("uptimeSec"),
        ),
        canControl = j.getBoolean("canControl"),
        serverTime = j.getLong("serverTime"),
    )
}

fun parseProcs(j: JSONObject) = ProcList(
    processes = j.getJSONArray("processes").map { p ->
        ProcInfo(
            name = p.getString("name"), count = p.getInt("count"),
            mem = if (p.isNull("mem")) null else p.getLong("mem"),
            cpu = if (p.isNull("cpu")) null else p.getDouble("cpu"),
            canQuit = p.getBoolean("canQuit"), why = p.str("why"),
        )
    },
    memUsed = j.getLong("memUsed"), memTotal = j.getLong("memTotal"),
)

object Api {
    /** The selected PC (Settings.current). Set by MainViewModel. */
    @Volatile var baseUrl: String = DEFAULT_URL

    suspend fun state(): PcState = parseState(request("/api/state", "GET", 10_000))
    suspend fun log(id: String): String = request("/api/apps/$id/log", "GET", 10_000).optString("log")
    suspend fun processes(): ProcList = parseProcs(request("/api/processes", "GET", 10_000))
    suspend fun quitProcess(name: String): JSONObject =
        post("/api/processes/quit?name=" + java.net.URLEncoder.encode(name, "UTF-8").replace("+", "%20"))
    /** Actions can take a while on the PC (Steam's clean quit), so POSTs get a long read timeout. */
    suspend fun post(path: String): JSONObject = request(path, "POST", 100_000)

    private suspend fun request(path: String, method: String, readTimeoutMs: Int): JSONObject = withContext(Dispatchers.IO) {
        val c = URL(baseUrl + path).openConnection() as HttpURLConnection
        try {
            c.requestMethod = method
            c.connectTimeout = 8_000
            c.readTimeout = readTimeoutMs
            c.useCaches = false
            // Required on POSTs: the server's CSRF guard (see web/CLAUDE.md).
            if (method == "POST") { c.setRequestProperty("X-PC-Remote", "1"); c.doOutput = true; c.outputStream.close() }
            val code = c.responseCode
            val text = (if (code in 200..299) c.inputStream else c.errorStream)?.bufferedReader()?.use { it.readText() } ?: ""
            val body = runCatching { JSONObject(text) }.getOrElse { JSONObject() }
            if (code !in 200..299) throw ApiException(body.optString("error").ifEmpty { "$code ${c.responseMessage ?: ""}".trim() })
            body
        } finally {
            c.disconnect()
        }
    }
}
