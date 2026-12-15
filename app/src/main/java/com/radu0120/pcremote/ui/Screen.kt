package com.radu0120.pcremote.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.ProvideTextStyle
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.radu0120.pcremote.ActionInfo
import com.radu0120.pcremote.AppInfo
import com.radu0120.pcremote.MainViewModel
import com.radu0120.pcremote.Pending
import com.radu0120.pcremote.Settings
import com.radu0120.pcremote.ProcInfo
import com.radu0120.pcremote.Toast
import com.radu0120.pcremote.Ui
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

// The look is Bookshelf's: warm paper, Lora headings,
// Nunito Sans body, flat cards with a 1 px edge and a soft shadow, no gradients.

/** A confirm sheet: tap, or press-and-hold for shutdown/restart. */
private data class SheetSpec(
    val icon: ImageVector, val tone: String, val title: String, val hint: String,
    val label: String, val hold: Boolean, val go: () -> Unit,
)

private fun toneOf(a: ActionInfo) = when (a.effect) { "shutdown" -> "danger"; "restart" -> "warn"; else -> "calm" }

/** (soft background, foreground) for a tone. */
@Composable
private fun toneColors(tone: String): Pair<Color, Color> {
    val p = LocalPalette.current
    return when (tone) {
        "danger" -> p.dangerSoft to p.danger
        "warn" -> p.warnSoft to p.warn
        "calm" -> p.accentSoft to p.accent
        else -> p.card2 to p.ink
    }
}

/** Bookshelf's book-cover colour (`hsl(var(--h) 22% 36%)`, darker in dark mode), hue from the app id. */
private fun coverColor(id: String, dark: Boolean): Color {
    var h = 0L
    for (c in id) h = (h * 31 + c.code) and 0xFFFFFFFFL
    return Color.hsl((h % 360).toFloat(), if (dark) .14f else .22f, if (dark) .30f else .36f)
}

private fun fmtUp(s: Long): String {
    val d = s / 86400; val h = s % 86400 / 3600; val m = s % 3600 / 60
    return if (d > 0) "${d}d ${h}h" else if (h > 0) "${h}h ${m}m" else "${m}m"
}

private fun fmtBytes(b: Long): String {
    val gb = b / 1073741824.0
    return if (gb >= 1) "%.1f GB".format(gb) else "${(b / 1048576.0).roundToInt()} MB"
}

// ---------- Bookshelf building blocks ----------

/** `.paper` / `.modal`: card colour, 1 px edge, soft warm shadow. */
@Composable
private fun Modifier.card(shape: Shape = RoundedCornerShape(14.dp)): Modifier {
    val p = LocalPalette.current
    return this
        .shadow(if (p.dark) 6.dp else 4.dp, shape, ambientColor = p.shadow.copy(alpha = if (p.dark) .3f else .07f), spotColor = p.shadow.copy(alpha = if (p.dark) .28f else .08f))
        .clip(shape).background(p.card).border(1.dp, p.edge, shape)
}

@Composable
private fun Modifier.bottomEdge(color: Color): Modifier = drawBehind {
    drawLine(color, Offset(0f, size.height), Offset(size.width, size.height), 1.dp.toPx())
}

/** `.btn` (primary), `.btn.ghost`, `.btn.danger`. */
@Composable
private fun Btn(
    text: String?, icon: ImageVector? = null, style: String = "primary", enabled: Boolean = true,
    spinner: Boolean = false, iconAfter: Boolean = false, modifier: Modifier = Modifier, onClick: () -> Unit,
) {
    val p = LocalPalette.current
    val shape = RoundedCornerShape(10.dp)
    val (bg, fg) = when (style) {
        "primary" -> p.accent to p.accentInk
        "danger" -> Color.Transparent to p.danger
        "danger-fill" -> p.danger to (if (p.dark) p.bg else Color.White)
        else -> Color.Transparent to p.ink
    }
    Row(
        modifier.alpha(if (enabled) 1f else .5f).clip(shape).background(bg)
            .then(if (bg == Color.Transparent) Modifier.border(1.dp, p.edge, shape) else Modifier)
            .clickable(enabled = enabled && !spinner, onClick = onClick).padding(horizontal = 14.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally),
    ) {
        if (spinner) CircularProgressIndicator(Modifier.size(15.dp), color = fg, strokeWidth = 2.dp)
        if (icon != null && !iconAfter && !spinner) Icon(icon, null, tint = fg, modifier = Modifier.size(16.dp))
        if (text != null) Text(text, color = fg, fontWeight = FontWeight.Bold, fontSize = 14.sp, maxLines = 1)
        if (icon != null && iconAfter) Icon(icon, null, tint = fg, modifier = Modifier.size(16.dp))
    }
}

/** `.icon-btn`: a quiet square, muted icon. */
@Composable
private fun IconBtn(icon: ImageVector, desc: String, onClick: () -> Unit) {
    val p = LocalPalette.current
    Box(Modifier.size(40.dp).clip(RoundedCornerShape(10.dp)).clickable(onClick = onClick), contentAlignment = Alignment.Center) {
        Icon(icon, desc, tint = p.muted, modifier = Modifier.size(21.dp))
    }
}

/** `.outline h2`: small uppercase muted label. */
@Composable
private fun Label(text: String, modifier: Modifier = Modifier) {
    Text(text.uppercase(), color = LocalPalette.current.muted, fontSize = 12.sp, fontWeight = FontWeight.ExtraBold, letterSpacing = 1.sp, modifier = modifier)
}

@Composable
private fun Chip(text: String) {
    val p = LocalPalette.current
    Text(text, color = p.accent, fontSize = 12.5.sp, fontWeight = FontWeight.Bold,
        modifier = Modifier.clip(CircleShape).background(p.accentSoft).padding(horizontal = 10.dp, vertical = 2.dp))
}

@Composable
private fun Bar(fraction: Float, color: Color, modifier: Modifier = Modifier) {
    val p = LocalPalette.current
    val w by animateFloatAsState(fraction.coerceIn(0f, 1f), tween(500), label = "bar")
    Box(modifier.fillMaxWidth().height(4.dp).clip(CircleShape).background(p.edge)) {
        Box(Modifier.fillMaxHeight().fillMaxWidth(w).clip(CircleShape).background(color))
    }
}

// ---------- the screen ----------

@Composable
fun PcRemoteScreen(vm: MainViewModel) {
    val ui by vm.ui.collectAsStateWithLifecycle()
    val p = LocalPalette.current
    var sheet by remember { mutableStateOf<SheetSpec?>(null) }
    var help by remember { mutableStateOf(false) }
    var settings by remember { mutableStateOf(false) }
    var procSort by remember { mutableStateOf<String?>(null) }   // "mem" | "cpu" while the Processes view is open
    val insets = WindowInsets.safeDrawing.asPaddingValues()

    fun askAction(a: ActionInfo) {
        if (a.confirm == null) return vm.runAction(a.id)
        val verb = if (a.kind == "quit") "Quit ${a.name}" else a.name
        sheet = SheetSpec(
            icon = Icons.named(a.icon), tone = if (a.kind == "power") toneOf(a) else "",
            title = if (a.kind == "power") "$verb the PC?" else "$verb?", hint = a.hint,
            label = if (a.confirm == "hold") "Hold to ${verb.lowercase()}" else verb, hold = a.confirm == "hold",
            go = { vm.runAction(a.id) },
        )
    }

    fun openProcs(sort: String) { procSort = sort; vm.openProcesses() }
    fun closeProcs() { procSort = null; vm.closeProcesses() }

    ProvideTextStyle(TextStyle(fontFamily = Nunito, color = p.ink, fontSize = 15.sp)) {
        Box(Modifier.fillMaxSize().background(p.bg)) {
            Column(Modifier.fillMaxSize()) {
                AppBar(ui, insets.calculateTopPadding(), onHelp = { help = true }, onSettings = { settings = true })
                val pending = ui.pc?.pending?.takeIf { !ui.offline }
                AnimatedVisibility(pending != null, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) {
                    pending?.let { Banner(it, ui.clockOffset, ui.pc?.canControl == true) { vm.runAction("cancel-shutdown") } }
                }
                Column(
                    Modifier.fillMaxSize().verticalScroll(rememberScrollState())
                        .padding(start = 18.dp, end = 18.dp, top = 18.dp, bottom = insets.calculateBottomPadding() + 40.dp),
                    verticalArrangement = Arrangement.spacedBy(26.dp),
                ) {
                    Body(ui, vm, ::askAction, ::openProcs, onPcs = { settings = true }) { a ->
                        sheet = SheetSpec(Icons.stop, "danger", "Stop ${a.name}?", "Closes the app and anything it started.",
                            "Stop ${a.name}", hold = false, go = { vm.appAction(a.id, "stop") })
                    }
                }
            }

            AnimatedVisibility(procSort != null, enter = slideInHorizontally { it } + fadeIn(), exit = slideOutHorizontally { it } + fadeOut()) {
                ProcessesView(ui, procSort ?: "mem", insets, onSort = { procSort = it }, onBack = ::closeProcs) { pr ->
                    val name = pr.name.removeSuffix(".exe")
                    val who = if (pr.count == 1) "it" else "its ${pr.count} processes"
                    sheet = SheetSpec(Icons.x, "danger", "Quit $name?",
                        "Asks $who to close, then force-quits whatever is left after 8 seconds. Unsaved work in it may be lost.",
                        "Quit $name", hold = false, go = { vm.quitProcess(pr.name) })
                }
            }
            BackHandler(enabled = procSort != null && sheet == null && !help && !settings) { closeProcs() }

            Toasts(ui.toasts, Modifier.align(Alignment.BottomCenter).padding(bottom = insets.calculateBottomPadding() + 18.dp))
            HelpSheet(help) { help = false }
            SettingsSheet(settings, ui.settings, vm) { settings = false }
            ConfirmSheet(sheet, onClose = { sheet = null })
            // A pcremote://add link (the PC page's "Open in PC Remote"): ask before adding.
            ConfirmSheet(ui.offer?.let { o ->
                SheetSpec(Icons.pc, "calm", "Add ${o.name}?",
                    "${o.url}\n\nThe app switches to it. To use its buttons, that PC's config.json must list this phone in allowControl; otherwise it's view only.",
                    "Add ${o.name}", hold = false, go = { vm.answerOffer(true) })
            }, onClose = { vm.answerOffer(false) })
        }
    }
}

@Composable
private fun AppBar(ui: Ui, top: Dp, onHelp: () -> Unit, onSettings: () -> Unit) {
    val p = LocalPalette.current
    Row(
        Modifier.fillMaxWidth().background(p.card).bottomEdge(p.edge)
            .padding(start = 20.dp, end = 10.dp, top = top + 10.dp, bottom = 10.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text("PC Remote", fontFamily = Lora, fontSize = 22.sp, fontWeight = FontWeight.SemiBold, color = p.head, modifier = Modifier.weight(1f))
        val dot = if (ui.offline) p.danger else if (ui.pc == null) p.muted else p.ok
        Row(
            Modifier.clip(CircleShape).background(p.bg).padding(horizontal = 11.dp, vertical = 5.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp),
        ) {
            Box(Modifier.size(8.dp).clip(CircleShape).background(dot))
            Text(if (ui.settings.pcs.isEmpty()) "No PC" else if (ui.offline) "Unreachable" else if (ui.pc == null) "Connecting" else "Online", color = p.muted, fontSize = 13.sp, fontWeight = FontWeight.Bold)
        }
        IconBtn(Icons.help, "How to add buttons", onHelp)
        IconBtn(Icons.settings, "Settings", onSettings)
    }
}

@Composable
private fun ColumnScope.Body(
    ui: Ui, vm: MainViewModel, askAction: (ActionInfo) -> Unit, openProcs: (String) -> Unit, onPcs: () -> Unit, askStop: (AppInfo) -> Unit,
) {
    val p = LocalPalette.current
    if (ui.settings.pcs.isEmpty()) return Welcome(vm)
    HostCard(ui, openProcs, onPcs)
    if (ui.pc == null && ui.offline) Notice(Icons.alert, "Can't reach the PC. Is Tailscale on, and the PC awake?")
    val pc = ui.pc ?: return
    if (!pc.canControl) Notice(Icons.eye, "View only. This device can't control the PC.")

    val acts = pc.actions.filter { it.id != "cancel-shutdown" }.map { a -> if (a.id in ui.busyActions) a.copy(busy = true) else a }
    val power = acts.filter { it.kind == "power" }
    val quit = acts.filter { it.kind == "quit" }
    val cmds = acts.filter { it.kind != "power" && it.kind != "quit" }
    if (pc.canControl && power.isNotEmpty()) Section("Power") {
        TileGrid(power, 3) { a ->
            Tile(a.name, Icons.named(a.icon), toneOf(a), a.busy, enabled = !a.busy && !(a.effect != null && pc.pending != null), sub = null, compact = true) { askAction(a) }
        }
    }
    if (pc.canControl && quit.isNotEmpty()) Section("Quit apps") {
        TileGrid(quit, 2) { a ->
            val sub = if (a.busy) "Quitting…" else if (a.running == true) "Running" else "Not running"
            Tile("Quit ${a.name}", Icons.named(a.icon), "", a.busy, enabled = !a.busy && a.running != false, sub = sub to (a.running == true)) { askAction(a) }
        }
    }
    if (pc.canControl && cmds.isNotEmpty()) Section("Commands") {
        TileGrid(cmds, 2) { a -> Tile(a.name, Icons.named(a.icon), "calm", a.busy, enabled = !a.busy, sub = null) { askAction(a) } }
    }
    pc.apps.groupBy { it.group }.forEach { (group, apps) ->
        Column {
            Text(group, fontFamily = Lora, fontSize = 21.sp, fontWeight = FontWeight.SemiBold, color = p.head, modifier = Modifier.padding(start = 2.dp, bottom = 10.dp))
            Column(Modifier.fillMaxWidth().card()) {
                apps.forEachIndexed { i, a ->
                    if (i > 0) Box(Modifier.fillMaxWidth().height(1.dp).background(p.edge))
                    AppRow(a, ui, pc.canControl, vm, onStop = { askStop(a) })
                }
            }
        }
    }
}

// ---------- host card ----------

@Composable
private fun HostCard(ui: Ui, openProcs: (String) -> Unit, onPcs: () -> Unit) {
    val p = LocalPalette.current
    val s = ui.pc?.system
    val canOpen = ui.pc?.canControl == true && !ui.offline
    Column(Modifier.fillMaxWidth().card(RoundedCornerShape(18.dp))) {
        val several = ui.settings.pcs.size > 1
        Row(Modifier.clickable(enabled = several, onClick = onPcs).padding(start = 20.dp, end = 20.dp, top = 18.dp, bottom = 14.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            Box(Modifier.size(44.dp).clip(RoundedCornerShape(12.dp)).background(p.accentSoft), contentAlignment = Alignment.Center) {
                Icon(Icons.pc, null, tint = p.accent, modifier = Modifier.size(22.dp))
            }
            Column(Modifier.weight(1f)) {
                Text(s?.host ?: ui.settings.currentPc?.name.orEmpty(), fontFamily = Lora, fontSize = 24.sp, fontWeight = FontWeight.SemiBold, color = p.head, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(s?.let { "Up ${fmtUp(it.uptimeSec)}" } ?: "Waiting for the PC", color = p.muted, fontSize = 14.sp, fontStyle = FontStyle.Italic, fontFamily = Lora)
            }
            if (several) Icon(Icons.chev, "Switch PC", tint = p.muted, modifier = Modifier.size(18.dp))
        }
        Box(Modifier.fillMaxWidth().height(1.dp).background(p.edge))
        Row(Modifier.fillMaxWidth()) {
            val mem = s?.let { it.memUsed * 100f / it.memTotal }
            Stat("CPU", s?.cpu?.let { "$it%" } ?: "–", null, s?.cpu?.toFloat(), (s?.cpu ?: 0) > 85, canOpen) { openProcs("cpu") }
            Box(Modifier.width(1.dp).height(100.dp).background(p.edge))
            Stat("Memory", mem?.let { "${it.roundToInt()}%" } ?: "–", s?.let { "${fmtBytes(it.memUsed)} of ${fmtBytes(it.memTotal)}" }, mem, (mem ?: 0f) > 90, canOpen) { openProcs("mem") }
        }
    }
}

@Composable
private fun RowScope.Stat(label: String, value: String, sub: String?, percent: Float?, hot: Boolean, clickable: Boolean, onClick: () -> Unit) {
    val p = LocalPalette.current
    Column(Modifier.weight(1f).clickable(enabled = clickable, onClick = onClick).padding(horizontal = 20.dp, vertical = 14.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Label(label, Modifier.weight(1f))
            if (clickable) Icon(Icons.chevRight, "See processes", tint = p.muted, modifier = Modifier.size(16.dp))
        }
        Text(value, fontSize = 22.sp, fontWeight = FontWeight.ExtraBold, color = if (hot) p.warn else p.head)
        Text(sub ?: " ", color = p.muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        Spacer(Modifier.height(8.dp))
        Bar((percent ?: 0f) / 100f, if (hot) p.warn else p.accent)
    }
}

// ---------- banner, notices, sections ----------

@Composable
private fun Banner(pending: Pending, clockOffset: Long, canControl: Boolean, onCancel: () -> Unit) {
    val p = LocalPalette.current
    val now by produceState(System.currentTimeMillis()) { while (true) { value = System.currentTimeMillis(); delay(1000) } }
    val left = ((pending.at - (now + clockOffset)) / 1000.0).roundToInt().coerceAtLeast(0)
    Row(
        Modifier.fillMaxWidth().background(p.dangerSoft).bottomEdge(p.danger.copy(alpha = .35f))
            .padding(start = 20.dp, top = 12.dp, bottom = 12.dp, end = 14.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Icon(Icons.power, null, tint = p.danger, modifier = Modifier.size(20.dp))
        Column(Modifier.weight(1f)) {
            Text(if (pending.kind == "restart") "Restarting" else "Shutting down", fontFamily = Lora, fontWeight = FontWeight.SemiBold, fontSize = 17.sp, color = p.danger)
            Text("in " + if (left > 0) "${left / 60}:${(left % 60).toString().padStart(2, '0')}" else "a moment", color = p.danger, fontSize = 13.sp, fontWeight = FontWeight.Bold)
        }
        if (canControl) Btn("Cancel", style = "danger-fill", onClick = onCancel)
    }
}

@Composable
private fun Notice(icon: ImageVector, text: String) {
    val p = LocalPalette.current
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(p.card2).border(1.dp, p.edge, RoundedCornerShape(14.dp))
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(icon, null, tint = p.muted, modifier = Modifier.size(20.dp))
        Text(text, color = p.muted, fontSize = 14.sp)
    }
}

@Composable
private fun Section(title: String, content: @Composable () -> Unit) {
    Column {
        Label(title, Modifier.padding(start = 2.dp, bottom = 10.dp))
        content()
    }
}

// ---------- tiles ----------

@Composable
private fun <T> TileGrid(items: List<T>, columns: Int, tile: @Composable RowScope.(T) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        items.chunked(columns).forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                row.forEach { tile(it) }
                repeat(columns - row.size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }
}

@Composable
private fun RowScope.Tile(label: String, icon: ImageVector, tone: String, busy: Boolean, enabled: Boolean, sub: Pair<String, Boolean>?, compact: Boolean = false, onClick: () -> Unit) {
    val p = LocalPalette.current
    val (soft, fg) = toneColors(tone)
    Column(
        Modifier.weight(1f).alpha(if (enabled) 1f else .5f).card().clickable(enabled = enabled, onClick = onClick).padding(if (compact) 12.dp else 14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(Modifier.size(40.dp).clip(CircleShape).background(soft), contentAlignment = Alignment.Center) {
            if (busy) CircularProgressIndicator(Modifier.size(16.dp), color = fg, strokeWidth = 2.dp)
            else Icon(icon, null, tint = fg, modifier = Modifier.size(19.dp))
        }
        Text(label, color = p.head, fontWeight = FontWeight.Bold, fontSize = if (compact) 14.sp else 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        if (sub != null) Row(Modifier.offset(y = (-6).dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Box(Modifier.size(7.dp).clip(CircleShape).background(if (sub.second) p.ok else p.edge))
            Text(sub.first, color = p.muted, fontSize = 13.sp)
        }
    }
}

// ---------- apps ----------

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun AppRow(a: AppInfo, ui: Ui, canControl: Boolean, vm: MainViewModel, onStop: () -> Unit) {
    val p = LocalPalette.current
    val uri = LocalUriHandler.current
    val busy = a.id in ui.busyApps
    val label = when (a.state) { "running" -> "Running"; "starting" -> "Starting…"; "failed" -> "Failed to start"; else -> "Stopped" }
    val open = a.id in ui.openRows || a.state == "failed"
    val chev by animateFloatAsState(if (open) 180f else 0f, label = "chev")
    val url = a.remoteUrl

    Column {
        Row(
            Modifier.fillMaxWidth().clickable { vm.toggleRow(a.id) }.padding(start = 14.dp, end = 8.dp, top = 12.dp, bottom = 12.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Cover(a)
            Column(Modifier.weight(1f)) {
                Text(a.name, color = p.head, fontWeight = FontWeight.ExtraBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    if (a.state == "failed" || a.state == "starting") label else a.description,
                    color = if (a.state == "failed") p.danger else p.muted, fontSize = 13.sp, lineHeight = 17.sp,
                    maxLines = 2, overflow = TextOverflow.Ellipsis,
                )
            }
            when {
                busy || a.state == "starting" -> Btn(null, style = "ghost", spinner = true) {}
                a.state == "running" && url != null -> Btn("Open", Icons.open, iconAfter = true) { uri.openUri(url) }
                a.state != "running" && a.canStart && canControl -> Btn("Start", Icons.play, "ghost") { vm.appAction(a.id, "start") }
            }
            Icon(Icons.chev, null, tint = p.muted, modifier = Modifier.size(18.dp).rotate(chev))
        }
        AnimatedVisibility(open, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) {
            Column(Modifier.padding(start = 14.dp, end = 14.dp, bottom = 14.dp)) {
                val facts = listOf(label, "port ${a.port}") + a.processes + (if (url != null) "reachable here" else "PC only")
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) { facts.forEach { Chip(it) } }
                val showStop = canControl && a.canStop && a.state != "stopped"
                if (showStop || a.canStart) Row(Modifier.padding(top = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (showStop) Btn("Stop", Icons.stop, "danger", enabled = !busy, onClick = onStop)
                    if (a.canStart) Btn(if (a.id in ui.logs) "Hide log" else "Log", Icons.log, "ghost") { vm.toggleLog(a.id) }
                }
                ui.logs[a.id]?.let { LogBox(it.ifEmpty { "(empty)" }) }
            }
        }
    }
}

/** The app's "book": a Bookshelf cover in miniature (spine shadow on the left), its initial in Lora. */
@Composable
private fun Cover(a: AppInfo) {
    val p = LocalPalette.current
    val pulse by rememberInfiniteTransition(label = "pulse").animateFloat(1f, .35f, infiniteRepeatable(tween(900), RepeatMode.Reverse), label = "a")
    val dot = when (a.state) { "running" -> p.ok; "starting" -> p.warn; "failed" -> p.danger; else -> p.edge }
    Box(Modifier.size(38.dp, 48.dp)) {
        Box(
            Modifier.size(38.dp, 48.dp).clip(RoundedCornerShape(topStart = 3.dp, bottomStart = 3.dp, topEnd = 7.dp, bottomEnd = 7.dp))
                .background(coverColor(a.id, p.dark))
                .drawBehind { drawRect(Color.Black.copy(alpha = .22f), size = size.copy(width = 3.dp.toPx())) },
            contentAlignment = Alignment.Center,
        ) { Text(a.name.take(1), color = Color(0xFFF4EFE6), fontFamily = Lora, fontWeight = FontWeight.SemiBold, fontSize = 19.sp) }
        Box(
            Modifier.align(Alignment.BottomEnd).offset(4.dp, 4.dp).size(14.dp).clip(CircleShape).background(p.card).padding(2.5.dp)
                .clip(CircleShape).alpha(if (a.state == "starting") pulse else 1f).background(dot)
        )
    }
}

@Composable
private fun LogBox(text: String) {
    val p = LocalPalette.current
    val scroll = rememberScrollState()
    LaunchedEffect(text) { scroll.scrollTo(scroll.maxValue) }
    Box(
        Modifier.padding(top = 12.dp).fillMaxWidth().heightIn(max = 240.dp).clip(RoundedCornerShape(10.dp))
            .background(p.card2).verticalScroll(scroll).padding(horizontal = 12.dp, vertical = 10.dp)
    ) {
        Text(text, color = p.muted, style = TextStyle(fontFamily = FontFamily.Monospace, fontSize = 11.5.sp, lineHeight = 17.sp))
    }
}

// ---------- processes ----------

@Composable
private fun ProcessesView(ui: Ui, sort: String, insets: PaddingValues, onSort: (String) -> Unit, onBack: () -> Unit, onQuit: (ProcInfo) -> Unit) {
    val p = LocalPalette.current
    val list = ui.procs
    val err = ui.procsError
    // Groups the server can't read (services, other users) have no numbers: they're counted in the summary instead.
    val readable = list?.processes.orEmpty().filter { it.mem != null }
    val rows = if (sort == "cpu") readable.sortedByDescending { it.cpu ?: 0.0 } else readable.sortedByDescending { it.mem ?: 0L }
    val max = if (sort == "cpu") (rows.firstOrNull()?.cpu ?: 0.0).coerceAtLeast(1.0) else (rows.firstOrNull()?.mem ?: 1L).toDouble()

    Column(Modifier.fillMaxSize().background(p.bg).clickable(remember { MutableInteractionSource() }, indication = null) {}) {
        Row(
            Modifier.fillMaxWidth().background(p.card).bottomEdge(p.edge)
                .padding(start = 6.dp, end = 14.dp, top = insets.calculateTopPadding() + 10.dp, bottom = 10.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            IconBtn(Icons.back, "Back", onBack)
            Text("Processes", fontFamily = Lora, fontSize = 22.sp, fontWeight = FontWeight.SemiBold, color = p.head, modifier = Modifier.weight(1f))
            Row(Modifier.clip(CircleShape).background(p.bg).padding(3.dp)) {
                listOf("mem" to "Memory", "cpu" to "CPU").forEach { (k, t) ->
                    Text(t, color = if (sort == k) p.accent else p.muted, fontWeight = FontWeight.Bold, fontSize = 13.sp,
                        modifier = Modifier.clip(CircleShape).background(if (sort == k) p.accentSoft else Color.Transparent)
                            .clickable { onSort(k) }.padding(horizontal = 12.dp, vertical = 5.dp))
                }
            }
        }
        LazyColumn(
            Modifier.fillMaxSize(),
            contentPadding = PaddingValues(start = 18.dp, end = 18.dp, top = 18.dp, bottom = insets.calculateBottomPadding() + 40.dp),
        ) {
            item {
                if (list == null) {
                    Box(Modifier.fillMaxWidth().padding(40.dp), contentAlignment = Alignment.Center) {
                        if (err != null) Text(err, color = p.danger) else CircularProgressIndicator(Modifier.size(24.dp), color = p.accent, strokeWidth = 2.dp)
                    }
                } else {
                    val listed = readable.sumOf { it.mem ?: 0L }
                    val other = (list.memUsed - listed).coerceAtLeast(0)
                    val hidden = list.processes.count { it.mem == null }
                    Column(Modifier.fillMaxWidth().card(RoundedCornerShape(18.dp)).padding(18.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Label("Memory in use")
                        Text("${fmtBytes(list.memUsed)} of ${fmtBytes(list.memTotal)}", fontFamily = Lora, fontWeight = FontWeight.SemiBold, fontSize = 21.sp, color = p.head)
                        Bar(list.memUsed.toFloat() / list.memTotal, p.accent, Modifier.padding(vertical = 4.dp))
                        Text(buildAnnotatedString {
                            withStyle(SpanStyle(fontWeight = FontWeight.Bold, color = p.ink)) { append(fmtBytes(listed)) }
                            append(" by the programs below. The other ")
                            withStyle(SpanStyle(fontWeight = FontWeight.Bold, color = p.ink)) { append(fmtBytes(other)) }
                            append(" is Windows itself (kernel, drivers, compressed memory), shared memory, and $hidden services or other users' programs PC Remote can't look into.")
                        }, color = p.muted, fontSize = 13.sp, lineHeight = 18.sp)
                    }
                    Spacer(Modifier.height(22.dp))
                    Label(if (sort == "cpu") "By CPU, last few seconds" else "By memory", Modifier.padding(start = 2.dp, bottom = 10.dp))
                }
            }
            itemsIndexed(rows, key = { _, r -> r.name + "|" + (r.why ?: "") }) { i, r ->
                val first = i == 0; val last = i == rows.lastIndex
                val shape = RoundedCornerShape(
                    topStart = if (first) 14.dp else 0.dp, topEnd = if (first) 14.dp else 0.dp,
                    bottomStart = if (last) 14.dp else 0.dp, bottomEnd = if (last) 14.dp else 0.dp,
                )
                Column(Modifier.fillMaxWidth().clip(shape).background(p.card)) {
                    if (!first) Box(Modifier.fillMaxWidth().height(1.dp).background(p.edge))
                    ProcRow(r, sort, max, r.name in ui.quitting) { onQuit(r) }
                }
            }
        }
    }
}

@Composable
private fun ProcRow(r: ProcInfo, sort: String, max: Double, quitting: Boolean, onClick: () -> Unit) {
    val p = LocalPalette.current
    val v = if (sort == "cpu") r.cpu ?: 0.0 else (r.mem ?: 0L).toDouble()
    Row(
        Modifier.fillMaxWidth().clickable(enabled = r.canQuit && !quitting, onClick = onClick).padding(horizontal = 16.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(r.name.removeSuffix(".exe"), color = if (r.canQuit) p.head else p.muted, fontWeight = FontWeight.Bold,
                    maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                if (r.count > 1) Text("×${r.count}", color = p.muted, fontSize = 13.sp)
                if (!r.canQuit) Icon(Icons.shield, r.why, tint = p.muted, modifier = Modifier.size(14.dp))
            }
            Text(
                listOfNotNull(
                    if (sort == "cpu") r.mem?.let { fmtBytes(it) } else r.cpu?.let { "CPU ${"%.1f".format(it)}%" },
                    r.why,
                ).joinToString(" · "),
                color = p.muted, fontSize = 12.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            Bar((v / max).toFloat(), if (r.canQuit) p.accent else p.muted.copy(alpha = .5f), Modifier.padding(top = 6.dp))
        }
        if (quitting) CircularProgressIndicator(Modifier.size(16.dp), color = p.accent, strokeWidth = 2.dp)
        else Text(
            if (sort == "cpu") "${"%.1f".format(r.cpu ?: 0.0)}%" else fmtBytes(r.mem ?: 0L),
            fontWeight = FontWeight.ExtraBold, color = p.head, fontSize = 15.sp, textAlign = TextAlign.End, modifier = Modifier.widthIn(min = 64.dp),
        )
    }
}

// ---------- sheets ----------

/** Bottom sheet frame: Bookshelf's `.modal` docked to the bottom, scrim behind, Back closes. */
@Composable
private fun Sheet(visible: Boolean, onClose: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    val p = LocalPalette.current
    BackHandler(enabled = visible, onBack = onClose)
    AnimatedVisibility(visible, enter = fadeIn(), exit = fadeOut()) {
        Box(Modifier.fillMaxSize().background(Color(0x66000000)).clickable(remember { MutableInteractionSource() }, indication = null, onClick = onClose))
    }
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.BottomCenter) {
        AnimatedVisibility(visible, enter = slideInVertically { it }, exit = slideOutVertically { it }) {
            Column(
                Modifier.widthIn(max = 560.dp).fillMaxWidth().card(RoundedCornerShape(topStart = 20.dp, topEnd = 20.dp))
                    .clickable(remember { MutableInteractionSource() }, indication = null) {}   // taps on the sheet don't reach the scrim
                    .padding(start = 22.dp, end = 22.dp, top = 10.dp, bottom = WindowInsets.safeDrawing.asPaddingValues().calculateBottomPadding() + 22.dp),
            ) {
                Box(Modifier.align(Alignment.CenterHorizontally).size(36.dp, 4.dp).clip(CircleShape).background(p.edge))
                Spacer(Modifier.height(16.dp))
                content()
            }
        }
    }
}

@Composable
private fun ConfirmSheet(spec: SheetSpec?, onClose: () -> Unit) {
    val p = LocalPalette.current
    // Keep the last spec while the exit animation runs.
    var shown by remember { mutableStateOf(spec) }
    if (spec != null) shown = spec
    Sheet(spec != null, onClose) {
        val s = shown ?: return@Sheet
        val (soft, fg) = toneColors(s.tone)
        Box(Modifier.size(52.dp).clip(CircleShape).background(soft), contentAlignment = Alignment.Center) {
            Icon(s.icon, null, tint = fg, modifier = Modifier.size(24.dp))
        }
        Spacer(Modifier.height(14.dp))
        Text(s.title, fontFamily = Lora, fontSize = 22.sp, fontWeight = FontWeight.SemiBold, color = p.head)
        if (s.hint.isNotEmpty()) Text(s.hint, color = p.muted, modifier = Modifier.padding(top = 6.dp))
        Spacer(Modifier.height(20.dp))
        GoButton(s, when (s.tone) { "danger" -> p.danger; "warn" -> p.warn; else -> p.accent }, onClose)
        Spacer(Modifier.height(10.dp))
        Btn("Cancel", style = "ghost", modifier = Modifier.fillMaxWidth().height(50.dp), onClick = onClose)
    }
}

@Composable
private fun GoButton(s: SheetSpec, color: Color, onClose: () -> Unit) {
    val p = LocalPalette.current
    val progress = remember(s) { Animatable(0f) }
    val scope = rememberCoroutineScope()
    val haptic = LocalHapticFeedback.current
    val fire = { s.go(); onClose() }
    val input = if (s.hold) Modifier.pointerInput(s) {
        awaitEachGesture {
            awaitFirstDown()
            val job = scope.launch {
                progress.animateTo(1f, tween(1200, easing = LinearEasing))
                haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                fire()
            }
            waitForUpOrCancellation()
            if (job.isActive) { job.cancel(); scope.launch { progress.snapTo(0f) } }
        }
    } else Modifier.clickable { fire() }
    val ink = if (p.dark) p.bg else Color.White
    Box(Modifier.fillMaxWidth().height(50.dp).clip(RoundedCornerShape(10.dp)).background(color).then(input), contentAlignment = Alignment.Center) {
        Box(Modifier.matchParentSize().drawBehind { drawRect(ink.copy(alpha = .25f), size = size.copy(width = size.width * progress.value)) })
        Text(s.label, color = ink, fontWeight = FontWeight.Bold, fontSize = 16.sp)
    }
}

/** How to add a button or an app. Keep in step with web/config.json's schema (README, web/CLAUDE.md). */
@Composable
private fun HelpSheet(visible: Boolean, onClose: () -> Unit) {
    val p = LocalPalette.current
    Sheet(visible, onClose) {
        // Title and X stay put; only the text below scrolls.
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(bottom = 6.dp)) {
            Text("Adding buttons", fontFamily = Lora, fontSize = 22.sp, fontWeight = FontWeight.SemiBold, color = p.head, modifier = Modifier.weight(1f))
            IconBtn(Icons.x, "Close", onClose)
        }
        Column(Modifier.heightIn(max = 580.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Para("Every button and app here comes from one file on the PC: config.json in the PC Remote folder (on the PC, open PC Remote → Settings → config.json). Nothing is set up in this app. Save the file and the new button shows up within a few seconds, here and on the web page.")
            HelpHead("1. Write the script")
            Para("Put a PowerShell script in the scripts folder, for example scripts\\open-steam-library.ps1. Whatever it prints is shown here as the message when it finishes.")
            HelpHead("2. Add it to config.json")
            Para("Add an entry to the \"actions\" list:")
            Code("""{
  "id": "steam-library",
  "name": "Steam library",
  "kind": "command",
  "script": "open-steam-library.ps1",
  "icon": "terminal",
  "confirm": "tap"
}""")
            Para("\"kind\" picks the section: \"power\" (Power), \"quit\" (Quit apps), anything else (Commands). \"confirm\" is \"tap\" for a confirm sheet, \"hold\" for press-and-hold, or left out to run on the first tap. \"args\" adds fixed arguments, \"hint\" a line of text in the confirm sheet.")
            Para("Icons: " + Icons.names.joinToString(", ") + ".")
            HelpHead("Quitting an app")
            Para("No script needed: use quit-app.ps1 with the app's process name. \"process\" makes the tile show whether it is running.")
            Code("""{
  "id": "quit-spotify",
  "name": "Spotify",
  "kind": "quit",
  "script": "quit-app.ps1",
  "args": ["-Name", "Spotify"],
  "process": "Spotify.exe",
  "icon": "x",
  "confirm": "tap"
}""")
            HelpHead("Adding an app")
            Para("Apps go in the \"apps\" list with a port (an app counts as running while something listens there) and a start command. Every field and the safety rules are in the README. An app that should open from the phone (\"remote\": \"serve\") also needs the server restarted: run web\\install-task.ps1.")
            HelpHead("Or ask an agent")
            Para("An AI coding agent with access to the PC can do all of this: ask it to \"add a PC Remote button that …\". The rules are in the pc-remote folder's notes (CLAUDE.md files).")
            Para("Only this PC and the phones listed in allowControl can use buttons; other devices see everything read-only.")
        }
    }
}

@Composable private fun HelpHead(t: String) = Text(t, fontFamily = Lora, fontWeight = FontWeight.SemiBold, fontSize = 17.sp, color = LocalPalette.current.head, modifier = Modifier.padding(top = 6.dp))
@Composable private fun Para(t: String) = Text(t, color = LocalPalette.current.ink, fontSize = 14.5.sp, lineHeight = 21.sp)
@Composable private fun Code(t: String) {
    val p = LocalPalette.current
    Text(t, color = p.ink, style = TextStyle(fontFamily = FontFamily.Monospace, fontSize = 12.sp, lineHeight = 18.sp),
        modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).background(p.card2).padding(horizontal = 12.dp, vertical = 10.dp))
}

// ---------- toasts ----------

/** Bookshelf's `.toast`: inverted (heading colour background, page colour text). */
@Composable
private fun Toasts(toasts: List<Toast>, modifier: Modifier) {
    val p = LocalPalette.current
    Column(modifier.widthIn(max = 440.dp).padding(horizontal = 18.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        toasts.forEach { t ->
            Row(
                Modifier.fillMaxWidth().shadow(8.dp, RoundedCornerShape(12.dp)).clip(RoundedCornerShape(12.dp)).background(if (t.error) p.danger else p.head)
                    .padding(horizontal = 16.dp, vertical = 11.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Icon(if (t.error) Icons.alert else Icons.check, null, tint = p.bg, modifier = Modifier.size(19.dp))
                Text(t.text, color = p.bg, fontSize = 14.sp, fontWeight = FontWeight.SemiBold)
            }
        }
    }
}

// ---------- settings ----------

/** First run (or every PC removed): how to connect one. */
@Composable
private fun Welcome(vm: MainViewModel) {
    val p = LocalPalette.current
    Column(Modifier.fillMaxWidth().card().padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text("Add your PC", fontFamily = Lora, fontSize = 24.sp, fontWeight = FontWeight.SemiBold, color = p.head)
        Para("PC Remote controls a Windows PC running the PC Remote server, over Tailscale. Install it on the PC first " +
            "(download the setup from the GitHub releases and run it), and keep Tailscale on, on both the PC and this phone.")
        AddPcForm(vm, onAdded = {}, onCancel = null)
    }
}

/** The QR instructions + an address field. Used by Welcome and the Settings sheet. */
@Composable
private fun AddPcForm(vm: MainViewModel, onAdded: () -> Unit, onCancel: (() -> Unit)?) {
    val p = LocalPalette.current
    var addr by remember { mutableStateOf("") }
    var err by remember { mutableStateOf<String?>(null) }
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(p.card2).padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text("On the PC, open PC Remote in a browser and click the QR button (\"Connect a phone\"). Scan it with this phone's camera, then tap \"Open in PC Remote\" on the page that opens.",
            color = p.ink, fontSize = 14.sp, lineHeight = 20.sp)
        Text("Or type its address:", color = p.muted, fontSize = 13.sp)
        val add = { err = vm.addPc(addr); if (err == null) { addr = ""; onAdded() } }
        BasicTextField(
            addr, { addr = it; err = null }, singleLine = true,
            textStyle = TextStyle(fontFamily = Nunito, fontSize = 15.sp, color = p.ink), cursorBrush = SolidColor(p.accent),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Done),
            keyboardActions = androidx.compose.foundation.text.KeyboardActions(onDone = { add() }),
            decorationBox = { inner ->
                Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).background(p.card).border(1.dp, if (err != null) p.danger else p.edge, RoundedCornerShape(10.dp)).padding(horizontal = 12.dp, vertical = 11.dp)) {
                    if (addr.isEmpty()) Text("mypc.tailnet-name.ts.net", color = p.muted.copy(alpha = .6f), fontSize = 15.sp)
                    inner()
                }
            },
        )
        err?.let { Text(it, color = p.danger, fontSize = 13.sp) }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Btn("Add", enabled = addr.isNotBlank()) { add() }
            if (onCancel != null) Btn("Cancel", style = "ghost") { onCancel() }
        }
    }
}

@Composable
private fun SettingsSheet(visible: Boolean, st: Settings, vm: MainViewModel, onClose: () -> Unit) {
    val p = LocalPalette.current
    var adding by remember { mutableStateOf(false) }
    Sheet(visible, { adding = false; onClose() }) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(bottom = 6.dp)) {
            Text("Settings", fontFamily = Lora, fontSize = 22.sp, fontWeight = FontWeight.SemiBold, color = p.head, modifier = Modifier.weight(1f))
            IconBtn(Icons.x, "Close") { adding = false; onClose() }
        }
        Column(Modifier.heightIn(max = 600.dp).verticalScroll(rememberScrollState())) {
            Label("PCs", Modifier.padding(start = 2.dp, top = 6.dp, bottom = 10.dp))
            Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).border(1.dp, p.edge, RoundedCornerShape(14.dp))) {
                st.pcs.forEachIndexed { i, pc ->
                    if (i > 0) Box(Modifier.fillMaxWidth().height(1.dp).background(p.edge))
                    val on = pc.url == st.current
                    Row(
                        Modifier.fillMaxWidth().clickable { vm.switchPc(pc.url); onClose() }.padding(start = 14.dp, end = 4.dp, top = 8.dp, bottom = 8.dp),
                        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        Box(Modifier.size(22.dp).clip(CircleShape).background(if (on) p.accent else p.card2).border(1.dp, if (on) p.accent else p.edge, CircleShape), contentAlignment = Alignment.Center) {
                            if (on) Icon(Icons.check, null, tint = p.accentInk, modifier = Modifier.size(14.dp))
                        }
                        Column(Modifier.weight(1f)) {
                            Text(pc.name, color = p.head, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(pc.url.substringAfter("://"), color = p.muted, fontSize = 12.5.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        IconBtn(Icons.x, "Remove ${pc.name}") { vm.removePc(pc.url) }
                    }
                }
            }
            Spacer(Modifier.height(10.dp))
            if (!adding) Btn("Add a PC", Icons.plus, "ghost", modifier = Modifier.fillMaxWidth()) { adding = true }
            else AddPcForm(vm, onAdded = { adding = false; onClose() }, onCancel = { adding = false })

            Label("Theme", Modifier.padding(start = 2.dp, top = 24.dp, bottom = 10.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Themes.forEach { t ->
                    val on = t.key == st.theme
                    val pal = if (p.dark) t.dark else t.light
                    Column(
                        Modifier.weight(1f).clip(RoundedCornerShape(12.dp)).background(pal.bg)
                            .border(if (on) 2.dp else 1.dp, if (on) p.accent else p.edge, RoundedCornerShape(12.dp))
                            .clickable { vm.setTheme(t.key) }.padding(vertical = 12.dp),
                        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Box(Modifier.size(28.dp).clip(CircleShape).background(pal.accent), contentAlignment = Alignment.Center) {
                            if (on) Icon(Icons.check, null, tint = pal.accentInk, modifier = Modifier.size(16.dp))
                        }
                        Text(t.name, color = pal.head, fontSize = 13.sp, fontWeight = FontWeight.Bold)
                    }
                }
            }

            Label("Appearance", Modifier.padding(start = 2.dp, top = 24.dp, bottom = 10.dp))
            Row(Modifier.fillMaxWidth().clip(CircleShape).background(p.bg).padding(3.dp)) {
                listOf("system" to "System", "light" to "Light", "dark" to "Dark").forEach { (k, t) ->
                    Text(t, color = if (st.mode == k) p.accent else p.muted, fontWeight = FontWeight.Bold, fontSize = 14.sp, textAlign = TextAlign.Center,
                        modifier = Modifier.weight(1f).clip(CircleShape).background(if (st.mode == k) p.accentSoft else Color.Transparent)
                            .clickable { vm.setMode(k) }.padding(vertical = 8.dp))
                }
            }
            Text("PC Remote ${com.radu0120.pcremote.BuildConfig.VERSION_NAME}", color = p.muted, fontSize = 12.5.sp,
                textAlign = TextAlign.Center, modifier = Modifier.fillMaxWidth().padding(top = 22.dp, bottom = 8.dp))
        }
    }
}
