import java.io.File
import java.util.Properties
import org.gradle.api.GradleException
import org.jetbrains.kotlin.gradle.dsl.JvmTarget
import org.jetbrains.kotlin.gradle.tasks.KotlinCompile

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("rust")
}

val tauriProperties = Properties().apply {
    val propFile = file("tauri.properties")
    if (propFile.exists()) {
        propFile.inputStream().use { load(it) }
    }
}

fun loadReleaseSigningProperties(): Properties? {
    val envStoreFile = System.getenv("ZOWNLOAD_ANDROID_KEYSTORE_PATH")?.trim().orEmpty()
    val envStorePassword = System.getenv("ZOWNLOAD_ANDROID_KEYSTORE_PASSWORD")
    val envKeyAlias = System.getenv("ZOWNLOAD_ANDROID_KEY_ALIAS")?.trim().orEmpty()
    val envKeyPassword = System.getenv("ZOWNLOAD_ANDROID_KEY_PASSWORD")
    if (
        envStoreFile.isNotEmpty() &&
        !envStorePassword.isNullOrEmpty() &&
        envKeyAlias.isNotEmpty() &&
        !envKeyPassword.isNullOrEmpty()
    ) {
        return Properties().apply {
            setProperty("storeFile", envStoreFile)
            setProperty("storePassword", envStorePassword)
            setProperty("keyAlias", envKeyAlias)
            setProperty("keyPassword", envKeyPassword)
        }
    }

    val candidates = buildList {
        System.getenv("ZOWNLOAD_ANDROID_SIGNING_PROPERTIES")?.trim()?.takeIf { it.isNotEmpty() }?.let {
            add(File(it))
        }
        System.getProperty("user.home")?.takeIf { it.isNotBlank() }?.let { home ->
            add(File(home, "zownload-signing/signing.properties"))
        }
        add(rootProject.file("keystore.properties"))
    }
    for (candidate in candidates) {
        if (candidate.isFile) {
            return Properties().apply {
                candidate.inputStream().use { load(it) }
            }
        }
    }
    return null
}

val releaseSigningProperties = loadReleaseSigningProperties()
val releaseStorePath = releaseSigningProperties?.getProperty("storeFile")?.trim().orEmpty()
val releaseStorePassword = releaseSigningProperties?.getProperty("storePassword").orEmpty()
val releaseKeyAlias = releaseSigningProperties?.getProperty("keyAlias")?.trim().orEmpty()
val releaseKeyPassword = releaseSigningProperties?.getProperty("keyPassword").orEmpty()
val releaseKeystoreFile = releaseStorePath.takeIf { it.isNotEmpty() }?.let { path ->
    val direct = File(path)
    if (direct.isAbsolute) direct else rootProject.file(path)
}
val hasReleaseSigning = releaseKeystoreFile?.isFile == true &&
    releaseStorePassword.isNotEmpty() &&
    releaseKeyAlias.isNotEmpty() &&
    releaseKeyPassword.isNotEmpty()

if (
    gradle.startParameter.taskNames.any { it.contains("Release", ignoreCase = true) } &&
    !hasReleaseSigning
) {
    throw GradleException(
        "Android release signing is not configured. Provide ZOWNLOAD_ANDROID_KEYSTORE_* env vars, " +
            "ZOWNLOAD_ANDROID_SIGNING_PROPERTIES, ~/zownload-signing/signing.properties, or ignored keystore.properties."
    )
}

android {
    compileSdk = 36
    buildToolsVersion = "36.0.0"
    ndkVersion = "30.0.16248370"
    namespace = "com.zownload.app"
    defaultConfig {
        manifestPlaceholders["usesCleartextTraffic"] = "false"
        applicationId = "com.zownload.app"
        minSdk = 24
        targetSdk = 36
        ndk {
            abiFilters += "arm64-v8a"
        }
        versionCode = tauriProperties.getProperty("tauri.android.versionCode", "1").toInt()
        versionName = tauriProperties.getProperty("tauri.android.versionName", "1.0")
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }
    signingConfigs {
        if (hasReleaseSigning) {
            create("release") {
                storeFile = releaseKeystoreFile
                storePassword = releaseStorePassword
                keyAlias = releaseKeyAlias
                keyPassword = releaseKeyPassword
            }
        }
    }
    buildTypes {
        getByName("debug") {
            manifestPlaceholders["usesCleartextTraffic"] = "true"
            isDebuggable = true
            isJniDebuggable = true
            isMinifyEnabled = false
            packaging {
                jniLibs.keepDebugSymbols.add("*/arm64-v8a/*.so")
                jniLibs.keepDebugSymbols.add("*/armeabi-v7a/*.so")
                jniLibs.keepDebugSymbols.add("*/x86/*.so")
                jniLibs.keepDebugSymbols.add("*/x86_64/*.so")
            }
        }
        getByName("release") {
            if (hasReleaseSigning) {
                signingConfig = signingConfigs.getByName("release")
            }
            optimization {
               enable = true
            }
            isShrinkResources = true
            proguardFiles(
                *fileTree(".") {
                  include("**/*.pro")
                  exclude("build/**")
                }.files.toTypedArray()
            )
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures {
        buildConfig = true
    }
    sourceSets.getByName("main").apply {
        val enginePackage = file("../../../../work/android/gate-5a/5a-06-package/package")
        require(enginePackage.isDirectory) {
            "Run scripts/android-engine/stage-android-package.ps1 before building Android."
        }
        jniLibs.srcDir(enginePackage.resolve("jniLibs"))
        assets.srcDir(enginePackage.resolve("apk-assets"))

        // The 0C spike files remain as historical device-test sources. The
        // production Kotlin plugin uses the staged 5A-06 package below.
    }
    externalNativeBuild {
        ndkBuild {
            path = file("src/main/jni/Android.mk")
        }
    }
    packaging {
        jniLibs.useLegacyPackaging = true
    }
    androidResources {
        noCompress += "zip"
    }
}

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_17
    }
}

tasks.withType<KotlinCompile>().configureEach {
    exclude(
        "**/AndroidSpikePlugin.kt",
        "**/SpikeDownloadService.kt",
        "**/VerifiedYtDlpUpdate.kt",
        // Gate 0C instrumentation sources remain as historical evidence, but
        // depend on the retired spike plugin and the removed 0.18.1 AARs.
        "**/ForegroundServiceDeviceTest.kt",
        "**/ForegroundTimeoutDeviceTest.kt",
        "**/HomeContinuationDeviceTest.kt",
        "**/MediaStoreZipDeviceTest.kt",
        "**/ProcessDeathDeviceTest.kt",
        "**/QuickJsDeviceTest.kt",
        "**/RecentsRemovalDeviceTest.kt",
        "**/WebViewRecreationDeviceTest.kt",
        "**/YtDlpUpdateDeviceTest.kt",
        "**/YoutubeMp3DeviceTest.kt",
    )
}

rust {
    rootDirRel = "../../../"
}

dependencies {
    implementation("androidx.webkit:webkit:1.14.0")
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.activity:activity-ktx:1.10.1")
    implementation("com.google.android.material:material:1.12.0")
    implementation("androidx.lifecycle:lifecycle-process:2.10.0")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.1.4")
    androidTestImplementation("androidx.test.espresso:espresso-core:3.5.0")
}

apply(from = file("tauri.build.gradle.kts"))
