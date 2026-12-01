// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

package com.zownload.app

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.util.Log
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicReference

@InvokeArg
class AndroidAnalyzeArgs {
    lateinit var url: String
}

@InvokeArg
class AndroidQualityArgs {
    lateinit var type: String
    var height: Int? = null
    var bitrate: Int? = null
}

@InvokeArg
class AndroidDownloadRequestArgs {
    lateinit var url: String
    lateinit var format: String
    lateinit var quality: AndroidQualityArgs
    var isPlaylist: Boolean = false
}

@InvokeArg
class AndroidDownloadOneArgs {
    lateinit var operationId: String
    lateinit var request: AndroidDownloadRequestArgs
    var album: String? = null
    var onProgress: Channel? = null
}

@InvokeArg
class AndroidCancelArgs {
    lateinit var operationId: String
}

@InvokeArg
class AndroidPublishOutputArgs {
    lateinit var path: String
    lateinit var displayName: String
    lateinit var format: String
    var downloadDir: String? = null
}

@InvokeArg
class AndroidCreatePendingZipArgs {
    lateinit var displayName: String
    var downloadDir: String? = null
}

@InvokeArg
class AndroidOpenPendingZipArgs {
    lateinit var uri: String
}

@InvokeArg
class AndroidPublishPendingZipArgs {
    lateinit var uri: String
    var displayName: String? = null
    var expectedBytes: Long = 0
}

@InvokeArg
class AndroidCleanupQueueArgs {
    lateinit var queueId: String
}

@InvokeArg
class AndroidLifecycleChannelArgs {
    var onSignal: Channel? = null
}

@InvokeArg
class AndroidForegroundServiceArgs {
    lateinit var title: String
    lateinit var detail: String
    var percent: Int = 0
    var indeterminate: Boolean = true
    lateinit var timeoutDetail: String
    var language: String? = null
}

@InvokeArg
class AndroidForegroundProgressArgs {
    lateinit var title: String
    lateinit var detail: String
    var percent: Int = 0
    var indeterminate: Boolean = true
    var language: String? = null
}

@InvokeArg
class AndroidOpenExternalUrlArgs {
    lateinit var url: String
}

@InvokeArg
class AndroidFetchReleaseArgs {
    var url: String? = null
}

private const val OFFICIAL_RELEASES_API_URL =
    "https://api.github.com/repos/zahidzta/zownload_application/releases/latest"

private val ANDROID_DEBUG_LOOPBACK_API_URL = Regex(
    """^http://(127\.0\.0\.1|localhost):\d+/.*$""",
)

private val ANDROID_RELEASE_APK_URL = Regex(
    """^https://github\.com/zahidzta/zownload_application/releases/download/app-v(\d+\.\d+\.\d+)/Zownload_\1_arm64-v8a\.apk$""",
)

private const val DEVELOPER_AUTHOR_URL = "https://github.com/zahidzta"
private const val DEVELOPER_REPOSITORY_URL = "https://github.com/zahidzta/zownload_application"

internal fun isAllowedAndroidReleaseApkUrl(rawUrl: String): Boolean =
    ANDROID_RELEASE_APK_URL.matches(rawUrl)

internal fun isAllowedDeveloperUrl(rawUrl: String): Boolean =
    rawUrl == DEVELOPER_AUTHOR_URL || rawUrl == DEVELOPER_REPOSITORY_URL

internal fun isAllowedAndroidReleasesApiUrl(rawUrl: String, isDebug: Boolean): Boolean =
    rawUrl == OFFICIAL_RELEASES_API_URL || (isDebug && ANDROID_DEBUG_LOOPBACK_API_URL.matches(rawUrl))

@TauriPlugin
class AndroidEnginePlugin(private val activity: Activity) : Plugin(activity) {
    private val appContext: Context = activity.applicationContext
    private val adapter: AndroidEngineAdapter
        get() = getOrCreateAdapter(appContext)

    init {
        warmUpAsync(appContext)
    }

    companion object {
        private val lifecycleChannel = AtomicReference<Channel?>(null)
        private val activeAdapter = AtomicReference<AndroidEngineAdapter?>(null)
        private val adapterLock = Any()
        private val warmupStarted = AtomicBoolean(false)

        private fun getOrCreateAdapter(context: Context): AndroidEngineAdapter {
            activeAdapter.get()?.let { return it }
            synchronized(adapterLock) {
                activeAdapter.get()?.let { return it }
                return AndroidEngineAdapter(context.applicationContext).also { activeAdapter.set(it) }
            }
        }

        internal fun warmUpAsync(context: Context) {
            if (!warmupStarted.compareAndSet(false, true)) return
            val appContext = context.applicationContext
            Thread({
                try {
                    getOrCreateAdapter(appContext)
                } catch (error: Exception) {
                    Log.w("ZownloadEngine", "Background Python warm-up deferred: ${error.message}")
                }
            }, "zownload-engine-warmup").apply {
                isDaemon = true
                start()
            }
        }

        internal fun onTaskRemoved(): Boolean = dispatchLifecycleSignal("task_removed")

        internal fun onForegroundTimeout(): Boolean = dispatchLifecycleSignal("foreground_timeout")

        internal fun hasActiveOperations(): Boolean = activeAdapter.get()?.hasActiveOperations() == true

        private fun dispatchLifecycleSignal(kind: String): Boolean {
            activeAdapter.get()?.cancelAllActive()
            val channel = lifecycleChannel.get() ?: return false
            // Never block the Android main thread inside onTaskRemoved/onTimeout:
            // Rust calls back into Tauri mobile plugin commands on the main Looper.
            Thread({
                try {
                    val payload = JSObject()
                    payload.put("kind", kind)
                    channel.send(payload)
                } catch (_: Exception) {
                }
            }, "zownload-lifecycle-$kind").start()
            return true
        }
    }

    // These methods bridge a single engine call. Queue state and retry policy
    // stay in Rust; worker threads keep blocking Python calls off the UI thread.
    @Command
    fun analyze(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(AndroidAnalyzeArgs::class.java)
        } catch (error: Exception) {
            invoke.resolve(failure(error))
            return
        }
        runOnWorker(invoke) { adapter.analyze(args.url) }
    }

    @Command
    fun downloadOne(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(AndroidDownloadOneArgs::class.java)
        } catch (error: Exception) {
            invoke.resolve(failure(error))
            return
        }
        val outputDirectory = File(appContext.cacheDir, "zownload-engine/${args.operationId}")
        val outputTemplate = File(outputDirectory, "%(title).200B [%(id)s].%(ext)s").absolutePath
        val request = requestJson(args.request)
        args.album?.takeIf { it.isNotBlank() }?.let { request.put("album", it) }
        runOnWorker(invoke) {
            adapter.downloadOne(request, args.operationId, outputTemplate) { progress ->
                try {
                    val payload = JSObject()
                    val keys = progress.keys()
                    while (keys.hasNext()) {
                        val key = keys.next()
                        payload.put(key, progress.get(key))
                    }
                    args.onProgress?.send(payload)
                } catch (_: Exception) {
                    // A detached Rust caller should not interrupt the engine.
                }
            }
        }
    }

    @Command
    fun cancel(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(AndroidCancelArgs::class.java)
        } catch (error: Exception) {
            invoke.resolve(failure(error))
            return
        }
        runOnWorker(invoke) { JSONObject().put("cancelled", adapter.cancel(args.operationId)) }
    }

    @Command
    fun publishOutput(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(AndroidPublishOutputArgs::class.java)
        } catch (error: Exception) {
            invoke.resolve(failure(error))
            return
        }
        runOnWorker(invoke) {
            val cacheRoot = File(appContext.cacheDir, "zownload-engine").canonicalFile
            val source = File(args.path).canonicalFile
            if (!source.path.startsWith(cacheRoot.path + File.separator)) {
                throw EngineBridgeException("engine_missing", "Android output is outside the private engine cache")
            }
            val targetDir = args.downloadDir?.trim()?.takeIf { it.isNotEmpty() }
            val published = if (targetDir != null) {
                publishSafOutput(
                    appContext,
                    targetDir,
                    source,
                    args.displayName,
                    args.format,
                )
            } else {
                publishMediaStoreOutput(
                    appContext,
                    source,
                    args.displayName,
                    args.format,
                )
            }
            JSONObject()
                .put("displayName", published.displayName)
                .put("mimeType", published.mimeType)
                .put("bytes", published.bytes)
        }
    }

    @Command
    fun createPendingZip(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(AndroidCreatePendingZipArgs::class.java)
        } catch (error: Exception) {
            invoke.resolve(failure(error))
            return
        }
        runOnWorker(invoke) {
            val targetDir = args.downloadDir?.trim()?.takeIf { it.isNotEmpty() }
            val pending = if (targetDir != null) {
                createPendingSafZip(appContext, targetDir, args.displayName)
            } else {
                createPendingMediaStoreZip(appContext, args.displayName)
            }
            JSONObject()
                .put("uri", pending.uri)
                .put("displayName", pending.displayName)
        }
    }

    @Command
    fun openPendingZipFd(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(AndroidOpenPendingZipArgs::class.java)
        } catch (error: Exception) {
            invoke.resolve(failure(error))
            return
        }
        runOnWorker(invoke) {
            val fd = if (isSafUri(args.uri)) {
                openPendingSafZipFd(appContext, args.uri)
            } else {
                openPendingMediaStoreZipFd(appContext, args.uri)
            }
            JSONObject().put("fd", fd)
        }
    }

    @Command
    fun publishPendingZip(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(AndroidPublishPendingZipArgs::class.java)
        } catch (error: Exception) {
            invoke.resolve(failure(error))
            return
        }
        runOnWorker(invoke) {
            val published = if (isSafUri(args.uri)) {
                publishPendingSafZip(
                    appContext,
                    args.uri,
                    args.displayName,
                    args.expectedBytes,
                )
            } else {
                publishPendingMediaStoreZip(
                    appContext,
                    args.uri,
                    args.expectedBytes,
                )
            }
            JSONObject()
                .put("uri", published.uri)
                .put("displayName", published.displayName)
                .put("bytes", published.bytes)
        }
    }

    @Command
    fun deletePendingZip(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(AndroidOpenPendingZipArgs::class.java)
        } catch (error: Exception) {
            invoke.resolve(failure(error))
            return
        }
        runOnWorker(invoke) {
            val deleted = if (isSafUri(args.uri)) {
                deletePendingSafZip(appContext, args.uri)
            } else {
                deletePendingMediaStoreZip(appContext, args.uri)
            }
            JSONObject().put("deleted", deleted)
        }
    }

    @Command
    fun cleanupOperation(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(AndroidCancelArgs::class.java)
        } catch (error: Exception) {
            invoke.resolve(failure(error))
            return
        }
        runOnWorker(invoke) {
            val cleaned = deleteOperationWorkDir(appContext.cacheDir, args.operationId)
            JSONObject().put("cleaned", cleaned)
        }
    }

    @Command
    fun cleanupQueueCache(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(AndroidCleanupQueueArgs::class.java)
        } catch (error: Exception) {
            invoke.resolve(failure(error))
            return
        }
        runOnWorker(invoke) {
            val cleaned = deleteQueueCacheDirs(appContext.cacheDir, args.queueId)
            JSONObject().put("cleaned", cleaned)
        }
    }

    @Command
    fun registerLifecycleChannel(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(AndroidLifecycleChannelArgs::class.java)
        } catch (error: Exception) {
            invoke.resolve(failure(error))
            return
        }
        lifecycleChannel.set(args.onSignal)
        invoke.resolve(success(JSONObject().put("registered", args.onSignal != null)))
    }

    @Command
    fun startForegroundService(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(AndroidForegroundServiceArgs::class.java)
        } catch (error: Exception) {
            invoke.resolve(failure(error))
            return
        }
        val ack = DownloadForegroundService.start(
            appContext,
            args.title,
            args.detail,
            args.percent,
            args.indeterminate,
            args.timeoutDetail,
            args.language,
        )
        runOnWorker(invoke) {
            val error = ack.await()
            if (error != null) {
                DownloadForegroundService.stop(appContext)
                throw EngineBridgeException("permission_denied", error)
            }
            JSONObject().put("started", true)
        }
    }

    @Command
    fun updateForegroundProgress(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(AndroidForegroundProgressArgs::class.java)
        } catch (error: Exception) {
            invoke.resolve(failure(error))
            return
        }
        DownloadForegroundService.updateProgress(
            appContext,
            args.title,
            args.detail,
            args.percent,
            args.indeterminate,
            args.language,
        )
        invoke.resolve(success(JSONObject().put("updated", true)))
    }

    @Command
    fun stopForegroundService(invoke: Invoke) {
        DownloadForegroundService.stop(appContext)
        invoke.resolve(success(JSONObject().put("stopped", true)))
    }

    @Command
    fun checkUpdate(invoke: Invoke) = runOnWorker(invoke) { adapter.checkUpdate() }

    @Command
    fun update(invoke: Invoke) = runOnWorker(invoke) { adapter.update() }

    @Command
    fun fetchLatestAppRelease(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(AndroidFetchReleaseArgs::class.java)
        } catch (error: Exception) {
            invoke.resolve(failure(error))
            return
        }
        val targetUrl = args.url?.trim()?.takeIf { it.isNotEmpty() } ?: OFFICIAL_RELEASES_API_URL
        if (!isAllowedAndroidReleasesApiUrl(targetUrl, BuildConfig.DEBUG)) {
            invoke.resolve(
                failure(EngineBridgeException("invalid_url", "URL is outside the allowed GitHub Releases API")),
            )
            return
        }
        runOnWorker(invoke) {
            val maxBytes = 512 * 1024
            val connection = (URL(targetUrl).openConnection() as HttpURLConnection).apply {
                requestMethod = "GET"
                connectTimeout = 15_000
                readTimeout = 30_000
                instanceFollowRedirects = true
                setRequestProperty("Accept", "application/vnd.github+json")
                setRequestProperty("User-Agent", "Zownload app updater")
            }
            try {
                val status = connection.responseCode
                if (status != HttpURLConnection.HTTP_OK) {
                    throw EngineBridgeException("unknown", "GitHub release check returned HTTP $status")
                }
                val contentLength = connection.contentLengthLong
                if (contentLength > maxBytes) {
                    throw EngineBridgeException("unknown", "GitHub release metadata is too large")
                }
                val buffer = ByteArrayOutputStream()
                connection.inputStream.use { input ->
                    val chunk = ByteArray(8192)
                    var total = 0
                    while (true) {
                        val read = input.read(chunk)
                        if (read < 0) break
                        total += read
                        if (total > maxBytes) {
                            throw EngineBridgeException("unknown", "GitHub release metadata is too large")
                        }
                        buffer.write(chunk, 0, read)
                    }
                }
                JSONObject().put("body", buffer.toString(Charsets.UTF_8.name()))
            } finally {
                connection.disconnect()
            }
        }
    }

    @Command
    fun openExternalUrl(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(AndroidOpenExternalUrlArgs::class.java)
        } catch (error: Exception) {
            invoke.resolve(failure(error))
            return
        }
        val targetUrl = args.url.trim()
        if (!isAllowedAndroidReleaseApkUrl(targetUrl) && !isAllowedDeveloperUrl(targetUrl)) {
            invoke.resolve(
                failure(EngineBridgeException("invalid_url", "URL is outside the allowed Android release or developer links")),
            )
            return
        }
        try {
            val intent = Intent(Intent.ACTION_VIEW, Uri.parse(targetUrl)).apply {
                addCategory(Intent.CATEGORY_BROWSABLE)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            Log.i("Zownload5C", "OPEN_EXTERNAL_URL url=$targetUrl")
            activity.startActivity(intent)
            invoke.resolve(success(JSONObject().put("opened", true)))
        } catch (error: ActivityNotFoundException) {
            invoke.resolve(
                failure(EngineBridgeException("unknown", "No browser is available to open the APK download link")),
            )
        } catch (error: Exception) {
            invoke.resolve(failure(error))
        }
    }

    private fun requestJson(request: AndroidDownloadRequestArgs): JSONObject {
        val quality = JSONObject().put("type", request.quality.type)
        request.quality.height?.let { quality.put("height", it) }
        request.quality.bitrate?.let { quality.put("bitrate", it) }
        return JSONObject()
            .put("url", request.url)
            .put("format", request.format)
            .put("quality", quality)
            .put("isPlaylist", request.isPlaylist)
    }

    private fun runOnWorker(invoke: Invoke, operation: () -> JSONObject) {
        Thread({
            try {
                invoke.resolve(success(operation()))
            } catch (error: Exception) {
                invoke.resolve(failure(error))
            }
        }, "zownload-android-engine").start()
    }

    private fun success(value: JSONObject): JSObject {
        val result = JSObject()
        result.put("ok", true)
        result.put("value", value)
        return result
    }

    private fun failure(error: Throwable): JSObject {
        val typed = error as? EngineBridgeException
        val detail = JSObject()
        detail.put("code", typed?.code ?: "unknown")
        detail.put("detail", typed?.message ?: error.message ?: error.javaClass.simpleName)
        val result = JSObject()
        result.put("ok", false)
        result.put("error", detail)
        return result
    }
}
