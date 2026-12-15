package com.radu0120.pcremote.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.radu0120.pcremote.R

/**
 * Bookshelf's look: soft and low-contrast, warm paper in
 * light mode, neutral grey in dark, a muted rose accent, Lora for headings and Nunito Sans for the rest.
 * Names follow its CSS variables. ok/warn are additions in the same muted key.
 */
@Immutable
data class Palette(
    val bg: Color, val card: Color, val card2: Color, val edge: Color,
    val ink: Color, val muted: Color, val head: Color,
    val accent: Color, val accentInk: Color, val accentSoft: Color, val danger: Color, val dangerSoft: Color,
    val ok: Color, val warn: Color, val warnSoft: Color,
    /** Shadow colour (Bookshelf: warm brown in light, black in dark). */
    val shadow: Color, val dark: Boolean,
)

private val Light = Palette(
    bg = Color(0xFFF3EDE2), card = Color(0xFFFCFAF5), card2 = Color(0xFFF6F0E5), edge = Color(0xFFE7DDCC),
    ink = Color(0xFF3A3128), muted = Color(0xFF756857), head = Color(0xFF2F2720),
    accent = Color(0xFF8A4A52), accentInk = Color.White, accentSoft = Color(0x1F8A4A52),
    danger = Color(0xFFA3453D), dangerSoft = Color(0x1FA3453D),
    ok = Color(0xFF5E7F4F), warn = Color(0xFFA9732A), warnSoft = Color(0x1FA9732A),
    shadow = Color(0xFF3C2814), dark = false,
)

private val Dark = Palette(
    bg = Color(0xFF19191B), card = Color(0xFF222225), card2 = Color(0xFF29292D), edge = Color(0xFF36363B),
    ink = Color(0xFFE2E2E0), muted = Color(0xFF9D9DA3), head = Color(0xFFF0F0EE),
    accent = Color(0xFFD19BA4), accentInk = Color(0xFF26181B), accentSoft = Color(0x24D19BA4),
    danger = Color(0xFFE08A82), dangerSoft = Color(0x24E08A82),
    ok = Color(0xFF9CC28A), warn = Color(0xFFD9B26F), warnSoft = Color(0x24D9B26F),
    shadow = Color.Black, dark = true,
)

/**
 * Colour schemes for Settings → Theme. "rose" is Bookshelf's own; the others keep its structure and swap the
 * accent and the paper's tint. Dark mode keeps Bookshelf's neutral greys and only swaps the accent.
 */
class Theme(val key: String, val name: String, val light: Palette, val dark: Palette)

private fun tinted(
    bg: Long, card: Long, card2: Long, edge: Long, ink: Long, muted: Long, head: Long,
    accent: Long, darkAccent: Long, darkAccentInk: Long,
) = Light.copy(
    bg = Color(bg), card = Color(card), card2 = Color(card2), edge = Color(edge),
    ink = Color(ink), muted = Color(muted), head = Color(head),
    accent = Color(accent), accentSoft = Color(accent).copy(alpha = .12f),
) to Dark.copy(accent = Color(darkAccent), accentInk = Color(darkAccentInk), accentSoft = Color(darkAccent).copy(alpha = .14f))

val Themes: List<Theme> = listOf(
    Theme("rose", "Rose", Light, Dark),
    tinted(0xFFEEF0E6, 0xFFFBFCF7, 0xFFF2F4EA, 0xFFDDE2D0, 0xFF2F362B, 0xFF66705C, 0xFF242B21, 0xFF4F6F52, 0xFF9DBF9E, 0xFF16201A)
        .let { (l, d) -> Theme("sage", "Sage", l, d) },
    tinted(0xFFECEFF3, 0xFFFAFBFD, 0xFFF1F4F8, 0xFFD9DFE7, 0xFF2B323B, 0xFF5F6B78, 0xFF1F262E, 0xFF47607F, 0xFF9DB4D6, 0xFF172030)
        .let { (l, d) -> Theme("slate", "Slate", l, d) },
    tinted(0xFFF1EDF0, 0xFFFCFAFC, 0xFFF5F0F4, 0xFFE4DAE2, 0xFF352C33, 0xFF6F6270, 0xFF2A2229, 0xFF6B4A7A, 0xFFC4A3D4, 0xFF221A27)
        .let { (l, d) -> Theme("plum", "Plum", l, d) },
)

val LocalPalette = staticCompositionLocalOf { Light }

/** mode: system | light | dark. */
@Composable
fun isDark(mode: String) = when (mode) { "light" -> false; "dark" -> true; else -> isSystemInDarkTheme() }

@Composable
fun PcTheme(theme: String, mode: String, content: @Composable () -> Unit) {
    val t = Themes.find { it.key == theme } ?: Themes.first()
    CompositionLocalProvider(LocalPalette provides if (isDark(mode)) t.dark else t.light, content = content)
}

// Variable fonts (wght axis), from Bookshelf's @fontsource-variable packages, Latin subset (OFL).
private fun variable(res: Int, vararg weights: FontWeight) = FontFamily(weights.map {
    Font(res, it, variationSettings = FontVariation.Settings(FontVariation.weight(it.weight)))
})

/** Headings, the brand, names: Bookshelf's `--read`. */
val Lora = variable(R.font.lora, FontWeight.Normal, FontWeight.Medium, FontWeight.SemiBold, FontWeight.Bold)

/** Everything else: Bookshelf's `--body`. */
val Nunito = variable(R.font.nunito_sans, FontWeight.Normal, FontWeight.SemiBold, FontWeight.Bold, FontWeight.ExtraBold)

// ---------- icons: Lucide-style stroke icons (24-unit viewBox), tinted by Icon() ----------

private fun stroke(name: String, vararg paths: String): ImageVector =
    ImageVector.Builder(name, 24.dp, 24.dp, 24f, 24f).apply {
        for (d in paths) addPath(
            pathData = addPathNodes(d), stroke = SolidColor(Color.Black), strokeLineWidth = 2f,
            strokeLineCap = StrokeCap.Round, strokeLineJoin = StrokeJoin.Round,
        )
    }.build()

object Icons {
    val power = stroke("power", "M12 2v10", "M18.4 6.6a9 9 0 1 1-12.77.04")
    val restart = stroke("restart", "M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8", "M21 3v5h-5")
    val lock = stroke("lock", "M5 11h14a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2z", "M7 11V7a5 5 0 0 1 10 0v4")
    val x = stroke("x", "M18 6 6 18M6 6l12 12")
    val open = stroke("open", "M15 3h6v6", "M10 14 21 3", "M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6")
    val play = stroke("play", "M7 4v16l13-8z")
    val stop = stroke("stop", "M7.5 5h9a2.5 2.5 0 0 1 2.5 2.5v9a2.5 2.5 0 0 1-2.5 2.5h-9A2.5 2.5 0 0 1 5 16.5v-9A2.5 2.5 0 0 1 7.5 5z")
    val log = stroke("log", "M4 6h16M4 12h16M4 18h10")
    val terminal = stroke("terminal", "m4 17 6-6-6-6", "M12 19h8")
    val chev = stroke("chev", "m6 9 6 6 6-6")
    val chevRight = stroke("chevRight", "m9 18 6-6-6-6")
    val back = stroke("back", "m15 18-6-6 6-6")
    val pc = stroke("pc", "M4 3h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z", "M8 21h8M12 17v4")
    val eye = stroke("eye", "M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z", "M9 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0")
    val check = stroke("check", "M20 6 9 17l-5-5")
    val alert = stroke("alert", "M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0", "M12 8v4M12 16h.01")
    val help = stroke("help", "M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0", "M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3", "M12 17h.01")
    val settings = stroke("settings", "M4 21v-7", "M4 10V3", "M12 21v-9", "M12 8V3", "M20 21v-5", "M20 12V3", "M1 14h6", "M9 8h6", "M17 16h6")
    val plus = stroke("plus", "M12 5v14", "M5 12h14")
    val shield = stroke("shield", "M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z")
    val discord = stroke("discord", "M7.9 20A9 9 0 1 0 4 16.1L2 22Z", "M8.5 12h.01M12 12h.01M15.5 12h.01")
    val steam = stroke("steam", "M6 11h4M8 9v4M15 12h.01M18 10h.01",
        "M17.32 5H6.68a4 4 0 0 0-3.98 3.59C2.6 9.42 2 14.46 2 16a3 3 0 0 0 3 3c1 0 1.5-.5 2-1l1.41-1.41A2 2 0 0 1 9.83 16h4.34a2 2 0 0 1 1.41.59L17 18c.5.5 1 1 2 1a3 3 0 0 0 3-3c0-1.54-.6-6.58-.69-7.26A4 4 0 0 0 17.32 5z")

    /** Icon names config.json can use in actions[].icon (listed in the help sheet; the page has the same set). */
    val names = listOf("power", "restart", "lock", "x", "play", "stop", "terminal", "discord", "steam")

    fun named(name: String) = when (name) {
        "power" -> power; "restart" -> restart; "lock" -> lock; "discord" -> discord; "steam" -> steam
        "stop" -> stop; "play" -> play; "terminal" -> terminal; else -> x
    }
}
