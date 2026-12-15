package com.radu0120.pcremote

import android.content.Context
import android.content.SharedPreferences
import android.net.Uri
import org.json.JSONArray
import org.json.JSONObject

/** A PC the app knows: its PC Remote server's tailnet address. */
data class Pc(val name: String, val url: String)

data class Settings(
    val theme: String = "rose",      // ui/Theme.kt Themes keys
    val mode: String = "system",     // system | light | dark
    val pcs: List<Pc> = if (DEFAULT_URL.isEmpty()) emptyList() else listOf(Pc(nameFromUrl(DEFAULT_URL), DEFAULT_URL)),
    val current: String = DEFAULT_URL,   // "" = no PC yet: the app shows "Add your PC" and doesn't poll
) {
    val currentPc: Pc? get() = pcs.find { it.url == current } ?: pcs.firstOrNull()
}

/** Settings on the phone (SharedPreferences). Nothing secret: access is decided by each PC per device. */
object Prefs {
    private lateinit var sp: SharedPreferences

    fun init(ctx: Context) { if (!::sp.isInitialized) sp = ctx.getSharedPreferences("pc-remote", Context.MODE_PRIVATE) }

    fun load(): Settings {
        val d = Settings()
        val pcs = runCatching {
            JSONArray(sp.getString("pcs", null) ?: return@runCatching null).let { a ->
                (0 until a.length()).map { a.getJSONObject(it).let { o -> Pc(o.getString("name"), o.getString("url")) } }
            }
        }.getOrNull() ?: d.pcs   // a saved empty list stays empty (the user removed every PC)
        val current = sp.getString("current", null)?.takeIf { c -> pcs.any { it.url == c } } ?: pcs.firstOrNull()?.url ?: ""
        return Settings(sp.getString("theme", null) ?: d.theme, sp.getString("mode", null) ?: d.mode, pcs, current)
    }

    fun save(s: Settings) {
        val a = JSONArray().apply { s.pcs.forEach { put(JSONObject().put("name", it.name).put("url", it.url)) } }
        sp.edit().putString("theme", s.theme).putString("mode", s.mode).putString("pcs", a.toString())
            .putString("current", s.current).apply()
    }
}

/**
 * "mypc.tail1234.ts.net", "https://x.ts.net/" → "https://x.ts.net". http is allowed (a LAN address),
 * nothing but scheme + host + port is kept. Null when it isn't an address.
 */
fun normalizeUrl(raw: String): String? {
    val t = raw.trim().ifEmpty { return null }
    val u = Uri.parse(if ("://" in t) t else "https://$t")
    val scheme = u.scheme?.lowercase()
    val host = u.host?.lowercase()
    if (scheme !in setOf("http", "https") || host.isNullOrEmpty() || host.any { !(it.isLetterOrDigit() || it in ".-") }) return null
    return "$scheme://$host" + (if (u.port > 0) ":${u.port}" else "")
}

/** A readable default name: the first label of the host ("mypc" → "Mypc"). */
fun nameFromUrl(url: String): String =
    (Uri.parse(url).host ?: url).substringBefore('.').replaceFirstChar { it.uppercase() }
