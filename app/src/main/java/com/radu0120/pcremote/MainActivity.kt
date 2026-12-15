package com.radu0120.pcremote

import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.radu0120.pcremote.ui.PcRemoteScreen
import com.radu0120.pcremote.ui.PcTheme
import com.radu0120.pcremote.ui.isDark

class MainActivity : ComponentActivity() {
    private val vm: MainViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        installSplashScreen()
        Prefs.init(applicationContext)   // before the ViewModel reads it
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        if (savedInstanceState == null) handle(intent)
        setContent {
            // Poll only while the screen is visible.
            LifecycleStartEffect(vm) {
                vm.start()
                onStopOrDispose { vm.stop() }
            }
            val ui by vm.ui.collectAsStateWithLifecycle()
            val dark = isDark(ui.settings.mode)
            // The theme can differ from the system's (Settings → Light/Dark): status bar icons follow the app.
            LaunchedEffect(dark) {
                val bar = if (dark) SystemBarStyle.dark(Color.TRANSPARENT) else SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT)
                enableEdgeToEdge(bar, bar)
            }
            PcTheme(ui.settings.theme, ui.settings.mode) { PcRemoteScreen(vm) }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handle(intent)
    }

    /** pcremote://add?url=…&name=… (manifest): offer to add that PC. */
    private fun handle(intent: Intent?) {
        val d = intent?.data ?: return
        if (d.scheme == "pcremote" && d.host == "add") vm.offerPc(d.getQueryParameter("url"), d.getQueryParameter("name"))
    }
}
