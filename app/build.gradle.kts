// PC Remote for Android: a native Jetpack Compose client of the PC's /api (web/server). See CLAUDE.md.
// Single-module project: this root project is the app. AGP 9 compiles Kotlin itself (no kotlin.android plugin).
import java.util.Properties

plugins {
    id("com.android.application") version "9.2.1"
    id("org.jetbrains.kotlin.plugin.compose") version "2.4.0"
}

// Optional, per developer (local.properties is gitignored): pcremote.defaultUrl=https://<pc>.<tailnet>.ts.net
// preloads that PC on a fresh install. Release builds from CI leave it empty, so the app starts at "Add your PC".
val localProps = Properties().apply { rootProject.file("local.properties").takeIf { it.exists() }?.reader()?.use(::load) }
val defaultUrl = localProps.getProperty("pcremote.defaultUrl", "").trim()
// Release signing: the real key from the environment (CI secrets) or local.properties (pcremote.keystore,
// pcremote.keystorePassword, pcremote.keyAlias), else this PC's debug key.
fun secret(env: String, prop: String): String? = System.getenv(env)?.takeIf { it.isNotBlank() } ?: localProps.getProperty(prop)
val keystore = secret("PCR_KEYSTORE", "pcremote.keystore")

android {
    namespace = "com.radu0120.pcremote"
    compileSdk { version = release(37) { minorApiLevel = 1 } }   // Compose 1.13 needs 37.1
    defaultConfig {
        applicationId = "com.radu0120.pcremote"
        minSdk = 26
        targetSdk = 36
        versionCode = 4
        versionName = "1.0.1"   // keep in step with web/server/Cargo.toml; the release workflow checks the tag
        buildConfigField("String", "DEFAULT_URL", "\"$defaultUrl\"")
    }
    signingConfigs {
        if (keystore != null) create("release") {
            storeFile = file(keystore)
            storePassword = secret("PCR_KEYSTORE_PASSWORD", "pcremote.keystorePassword")
            keyAlias = secret("PCR_KEY_ALIAS", "pcremote.keyAlias")
            keyPassword = secret("PCR_KEY_PASSWORD", "pcremote.keyPassword") ?: storePassword
        }
    }
    buildTypes {
        // The build to install: R8-shrunk and optimized (a debug Compose build is several times slower).
        // Signed with the release key when PCR_KEYSTORE is set, else with the debug key (installs over earlier
        // personal builds). An APK signed with one key can't be updated by one signed with the other.
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            signingConfig = signingConfigs.getByName(if (keystore != null) "release" else "debug")
        }
    }
    buildFeatures { compose = true; buildConfig = true }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    val bom = platform("androidx.compose:compose-bom:2026.12.00")
    implementation(bom)
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.foundation:foundation")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.13.0")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.11.1")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.11.1")
    implementation("androidx.core:core-splashscreen:1.2.0")
}
