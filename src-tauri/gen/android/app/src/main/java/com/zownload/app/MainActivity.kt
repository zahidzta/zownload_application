// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

package com.zownload.app

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.util.Log
import android.view.View
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import org.json.JSONObject
import java.util.concurrent.atomic.AtomicReference

private val SHARE_URL_REGEX = Regex("""https?://[^\s<>"'`{}\[\]|\\^]+""", RegexOption.IGNORE_CASE)

internal fun extractSharedUrl(rawText: String?): String? {
  val text = rawText?.trim().takeUnless { it.isNullOrEmpty() } ?: return null
  val rawMatch = SHARE_URL_REGEX.find(text)?.value ?: return null
  var candidate = rawMatch.trimEnd('.', ',', ';', '!', '?')
  while (candidate.isNotEmpty()) {
    val last = candidate.last()
    val pair = when (last) {
      ')' -> '('
      ']' -> '['
      '}' -> '{'
      else -> null
    } ?: break
    if (candidate.count { it == last } > candidate.count { it == pair }) {
      candidate = candidate.dropLast(1).trimEnd('.', ',', ';', '!', '?')
    } else {
      break
    }
  }
  return candidate.takeIf { it.startsWith("http://", ignoreCase = true) || it.startsWith("https://", ignoreCase = true) }
}

class MainActivity : TauriActivity() {
  @Volatile
  private var appWebView: WebView? = null
  private val pendingSharedUrl = AtomicReference<String?>(null)
  private val backCallback = object : OnBackPressedCallback(false) {
    override fun handleOnBackPressed() {
      dispatchWindowEvent("zownload:android-back")
    }
  }
  private val openDocumentTree = registerForActivityResult(
    object : ActivityResultContracts.OpenDocumentTree() {
      override fun createIntent(context: Context, input: Uri?): Intent {
        return super.createIntent(context, input).apply {
          addFlags(
            Intent.FLAG_GRANT_READ_URI_PERMISSION or
              Intent.FLAG_GRANT_WRITE_URI_PERMISSION or
              Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION or
              Intent.FLAG_GRANT_PREFIX_URI_PERMISSION,
          )
        }
      }
    },
  ) { uri -> handleFolderPicked(uri) }

  private inner class AndroidUiBridge {
    @JavascriptInterface
    fun setCanGoBack(enabled: Boolean) {
      runOnUiThread { backCallback.isEnabled = enabled }
    }

    @JavascriptInterface
    fun consumePendingSharedUrl(): String? = pendingSharedUrl.getAndSet(null)

    @JavascriptInterface
    fun pickDownloadFolder() {
      runOnUiThread {
        try {
          openDocumentTree.launch(null)
        } catch (error: Exception) {
          dispatchFolderPicked(null, error.message ?: "folder_picker_unavailable")
        }
      }
    }

    @JavascriptInterface
    fun openExternalUrl(url: String): Boolean {
      val target = url.trim()
      if (!isAllowedDeveloperUrl(target)) {
        return false
      }
      return try {
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(target)).apply {
          addCategory(Intent.CATEGORY_BROWSABLE)
          addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        Log.i("Zownload6A", "OPEN_DEVELOPER_URL url=$target")
        startActivity(intent)
        true
      } catch (_: ActivityNotFoundException) {
        false
      } catch (_: Exception) {
        false
      }
    }
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    val canvasColor = Color.parseColor("#0A0A0A")
    enableEdgeToEdge(
      statusBarStyle = SystemBarStyle.dark(canvasColor),
      navigationBarStyle = SystemBarStyle.dark(canvasColor),
    )
    super.onCreate(savedInstanceState)
    window.decorView.setBackgroundColor(canvasColor)
    applySystemBarInsets()
    onBackPressedDispatcher.addCallback(this, backCallback)
    handleShareIntent(intent, dispatchNow = false)
    if (Build.VERSION.SDK_INT >= 33 &&
      checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
    ) {
      requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 108)
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    webView.setBackgroundColor(Color.parseColor("#0A0A0A"))
    appWebView = webView
    webView.addJavascriptInterface(AndroidUiBridge(), "__zownloadAndroid")
    applySystemBarInsets()
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    setIntent(intent)
    handleShareIntent(intent, dispatchNow = true)
  }

  private fun handleShareIntent(intent: Intent?, dispatchNow: Boolean) {
    if (intent?.action != Intent.ACTION_SEND) return
    val mimeType = intent.type ?: return
    if (!mimeType.startsWith("text/", ignoreCase = true)) return
    val shared = extractSharedUrl(intent.getStringExtra(Intent.EXTRA_TEXT))
      ?: extractSharedUrl(intent.getStringExtra(Intent.EXTRA_SUBJECT))
      ?: return
    pendingSharedUrl.set(shared)
    if (dispatchNow) {
      dispatchWindowEvent("zownload:shared-url")
    }
  }

  private fun handleFolderPicked(uri: Uri?) {
    if (uri == null) {
      dispatchFolderPicked(null, null)
      return
    }
    try {
      contentResolver.takePersistableUriPermission(
        uri,
        Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
      )
      dispatchFolderPicked(uri.toString(), null)
    } catch (error: SecurityException) {
      dispatchFolderPicked(null, error.message ?: "permission_denied")
    }
  }

  private fun dispatchFolderPicked(uri: String?, error: String?) {
    val payload = JSONObject()
      .put("uri", uri ?: JSONObject.NULL)
      .put("error", error ?: JSONObject.NULL)
      .toString()
    runOnUiThread {
      appWebView?.evaluateJavascript(
        "window.dispatchEvent(new CustomEvent('zownload:folder-picked', { detail: $payload }))",
        null,
      )
    }
  }

  private fun dispatchWindowEvent(name: String) {
    runOnUiThread {
      appWebView?.evaluateJavascript("window.dispatchEvent(new CustomEvent('$name'))", null)
    }
  }

  private fun applySystemBarInsets() {
    val contentView = findViewById<View>(android.R.id.content) ?: return
    contentView.setBackgroundColor(Color.parseColor("#0A0A0A"))
    ViewCompat.setOnApplyWindowInsetsListener(contentView) { view, windowInsets ->
      val bars = windowInsets.getInsets(
        WindowInsetsCompat.Type.systemBars() or
          WindowInsetsCompat.Type.displayCutout() or
          WindowInsetsCompat.Type.ime(),
      )
      view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
      WindowInsetsCompat.CONSUMED
    }
    ViewCompat.requestApplyInsets(contentView)
  }
}
