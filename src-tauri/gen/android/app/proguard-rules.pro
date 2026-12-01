# SPDX-License-Identifier: GPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 zahidzta

# Preserve annotations, generics, and stack trace line numbers for R8 release builds.
-keepattributes *Annotation*,Signature,InnerClasses,EnclosingMethod,SourceFile,LineNumberTable

# Tauri Android plugin reflection and IPC argument classes
-keep class app.tauri.** { *; }
-keep @app.tauri.annotation.TauriPlugin class * { *; }
-keep @app.tauri.annotation.InvokeArg class * { *; }
-keep class * extends app.tauri.plugin.Plugin {
    <init>(...);
    @app.tauri.annotation.Command <methods>;
}

# Zownload Android entrypoints, JNI bridge, and foreground service
-keep class com.zownload.app.MainActivity { *; }
-keep class com.zownload.app.MainActivity$* { *; }
-keepclassmembers class * {
    @android.webkit.JavascriptInterface <methods>;
}
-keep class com.zownload.app.AndroidEnginePlugin { *; }
-keep class com.zownload.app.AndroidEnginePlugin$* { *; }
-keep class com.zownload.app.NativePythonBridge { *; }
-keep class com.zownload.app.DownloadForegroundService { *; }
-keep class com.zownload.app.DownloadForegroundService$* { *; }

# Keep JNI native methods
-keepclasseswithmembernames,includedescriptorclasses class * {
    native <methods>;
}
