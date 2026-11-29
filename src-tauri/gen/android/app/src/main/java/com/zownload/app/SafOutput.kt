// SPDX-License-Identifier: GPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 zahidzta

package com.zownload.app

import android.content.ContentResolver
import android.content.Context
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Environment
import android.provider.DocumentsContract
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileInputStream
import java.io.FileNotFoundException
import java.io.IOException
import java.util.Locale

internal fun isSafUri(uriText: String?): Boolean =
    uriText != null && uriText.startsWith("content://") && !uriText.startsWith("content://media/")

private fun decodePercentUtf8(encoded: String): String {
    val bytes = ByteArrayOutputStream(encoded.length)
    var index = 0
    while (index < encoded.length) {
        val ch = encoded[index]
        if (ch == '%' && index + 2 < encoded.length) {
            val hex = encoded.substring(index + 1, index + 3)
            val value = hex.toIntOrNull(16)
            if (value != null) {
                bytes.write(value)
                index += 3
                continue
            }
        }
        val utf8 = encoded.substring(index, index + 1).toByteArray(Charsets.UTF_8)
        bytes.write(utf8)
        index += 1
    }
    return bytes.toString(Charsets.UTF_8.name())
}

internal fun resolvePrimaryExternalFilePath(
    treeUriText: String,
    fileName: String,
    storageRoot: String = "/storage/emulated/0",
): String? {
    val prefix = "content://com.android.externalstorage.documents/tree/"
    if (!treeUriText.startsWith(prefix)) return null
    val afterTree = treeUriText.removePrefix(prefix)
    val rawTreeId = afterTree.substringBefore("/document/").substringBefore('?')
    if (rawTreeId.isEmpty()) return null
    val treeDocId = decodePercentUtf8(rawTreeId)
    if (!treeDocId.startsWith("primary:")) return null
    val relativeDir = treeDocId.removePrefix("primary:").trim('/')
    val cleanFile = fileName.trimStart('/')
    if (cleanFile.isEmpty()) return null
    val root = storageRoot.trimEnd('/')
    return if (relativeDir.isEmpty()) {
        "$root/$cleanFile"
    } else {
        "$root/$relativeDir/$cleanFile"
    }
}

internal fun resolvePrimaryExternalFilePath(treeUri: Uri, fileName: String): String? =
    resolvePrimaryExternalFilePath(
        treeUri.toString(),
        fileName,
        Environment.getExternalStorageDirectory().absolutePath,
    )

private fun findOwnedPersistedTreeUri(context: Context, docUri: Uri): Uri? {
    if (docUri.scheme != "content" || docUri.authority.isNullOrBlank()) return null
    val treeDocId = try {
        DocumentsContract.getTreeDocumentId(docUri)
    } catch (_: Exception) {
        null
    } ?: return null
    return context.contentResolver.persistedUriPermissions.firstOrNull { permission ->
        permission.isWritePermission &&
            permission.uri.authority == docUri.authority &&
            try {
                DocumentsContract.getTreeDocumentId(permission.uri) == treeDocId
            } catch (_: Exception) {
                false
            }
    }?.uri
}

private fun requireWritableTreeParent(context: Context, treeUriText: String): Pair<Uri, Uri> {
    if (!isSafUri(treeUriText)) {
        throw EngineBridgeException("permission_denied", "Invalid Android download folder URI")
    }
    val treeUri = Uri.parse(treeUriText)
    val hasPermission = context.contentResolver.persistedUriPermissions.any { permission ->
        permission.uri == treeUri && permission.isWritePermission
    }
    if (!hasPermission) {
        throw EngineBridgeException(
            "permission_denied",
            "Missing persisted write permission for the selected download folder",
        )
    }
    val treeDocId = try {
        DocumentsContract.getTreeDocumentId(treeUri)
    } catch (error: Exception) {
        throw EngineBridgeException("permission_denied", error.message ?: "Invalid folder tree URI")
    }
    val parentDocUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, treeDocId)
    val writable = try {
        context.contentResolver.query(
            parentDocUri,
            arrayOf(
                DocumentsContract.Document.COLUMN_MIME_TYPE,
                DocumentsContract.Document.COLUMN_FLAGS,
            ),
            null,
            null,
            null,
        )?.use { cursor ->
            if (!cursor.moveToFirst()) return@use false
            val mime = cursor.getString(0)
            val flags = cursor.getInt(1)
            mime == DocumentsContract.Document.MIME_TYPE_DIR &&
                (flags and DocumentsContract.Document.FLAG_DIR_SUPPORTS_CREATE) != 0
        } ?: false
    } catch (error: Exception) {
        throw mapSafFailure(error)
    }
    if (!writable) {
        throw EngineBridgeException("permission_denied", "Selected download folder is not writable")
    }
    return treeUri to parentDocUri
}

private fun listTreeChildNamesLower(
    resolver: ContentResolver,
    treeUri: Uri,
    excludeName: String? = null,
): Set<String> {
    val childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(
        treeUri,
        DocumentsContract.getTreeDocumentId(treeUri),
    )
    val names = HashSet<String>()
    resolver.query(
        childrenUri,
        arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME),
        null,
        null,
        null,
    )?.use { cursor ->
        while (cursor.moveToNext()) {
            val name = cursor.getString(0) ?: continue
            if (excludeName != null && name == excludeName) continue
            names.add(name.lowercase(Locale.ROOT))
        }
    } ?: throw IOException("Could not list files in selected download folder")
    return names
}

private fun queryDocumentDisplayName(resolver: ContentResolver, docUri: Uri): String? =
    resolver.query(
        docUri,
        arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME),
        null,
        null,
        null,
    )?.use { cursor ->
        if (cursor.moveToFirst()) cursor.getString(0) else null
    }

private fun scanSafFileIfLocal(
    context: Context,
    treeUri: Uri,
    displayName: String,
    mimeType: String,
) {
    val path = resolvePrimaryExternalFilePath(treeUri, displayName) ?: return
    try {
        MediaScannerConnection.scanFile(context, arrayOf(path), arrayOf(mimeType), null)
    } catch (_: Exception) {
        // Scanning is best-effort for gallery/music apps; the SAF write already succeeded.
    }
}

internal fun publishSafOutput(
    context: Context,
    treeUriText: String,
    source: File,
    displayName: String,
    format: String,
): PublishedMediaStoreOutput {
    if (!source.isFile || source.length() == 0L) {
        throw EngineBridgeException("engine_missing", "Android engine output is missing or empty")
    }
    val (extension, mimeType) = when (format) {
        "mp3" -> "mp3" to "audio/mpeg"
        "mp4" -> "mp4" to "video/mp4"
        else -> throw EngineBridgeException("engine_missing", "Unsupported Android output format")
    }
    val sourceBytes = source.length()
    if (!isSafeDisplayName(displayName, extension) || sourceBytes <= 0L) {
        throw EngineBridgeException("engine_missing", "Invalid Android output name or size")
    }

    val resolver = context.contentResolver
    val (treeUri, parentDocUri) = requireWritableTreeParent(context, treeUriText)
    val safeName = try {
        val existingLower = listTreeChildNamesLower(resolver, treeUri)
        chooseMediaStoreDisplayName(displayName) { candidate ->
            existingLower.contains(candidate.lowercase(Locale.ROOT))
        }
    } catch (error: Exception) {
        throw mapSafFailure(error)
    }

    val docUri = try {
        DocumentsContract.createDocument(resolver, parentDocUri, mimeType, safeName)
    } catch (error: Exception) {
        throw mapSafFailure(error)
    } ?: throw EngineBridgeException("permission_denied", "Could not create file in selected folder")

    try {
        var copied = 0L
        val output = resolver.openOutputStream(docUri, "w")
            ?: throw IOException("Could not open selected download file for writing")
        output.use { target ->
            source.inputStream().use { input -> copied = copyAndCount(input, target) }
        }
        if (copied != sourceBytes) {
            throw IOException("Download output size does not match the engine result")
        }
        val actualName = queryDocumentDisplayName(resolver, docUri) ?: safeName
        scanSafFileIfLocal(context, treeUri, actualName, mimeType)
        return PublishedMediaStoreOutput(docUri.toString(), actualName, mimeType, copied)
    } catch (error: Exception) {
        try {
            DocumentsContract.deleteDocument(resolver, docUri)
        } catch (cleanup: Exception) {
            error.addSuppressed(cleanup)
        }
        throw mapSafFailure(error)
    }
}

internal fun createPendingSafZip(
    context: Context,
    treeUriText: String,
    displayName: String,
): PendingMediaStoreZip {
    if (!isSafeDisplayName(displayName, "zip")) {
        throw EngineBridgeException("engine_missing", "Invalid Android ZIP output name")
    }
    val resolver = context.contentResolver
    val (treeUri, parentDocUri) = requireWritableTreeParent(context, treeUriText)
    val (targetZipName, workingName) = try {
        val existingLower = listTreeChildNamesLower(resolver, treeUri)
        val zipName = chooseMediaStoreDisplayName(displayName) { candidate ->
            existingLower.contains(candidate.lowercase(Locale.ROOT))
        }
        val partName = chooseMediaStoreDisplayName("$zipName.part") { candidate ->
            existingLower.contains(candidate.lowercase(Locale.ROOT))
        }
        zipName to partName
    } catch (error: Exception) {
        throw mapSafFailure(error)
    }

    val docUri = try {
        // Use application/octet-stream so ExternalStorageProvider keeps the .part suffix intact.
        DocumentsContract.createDocument(
            resolver,
            parentDocUri,
            "application/octet-stream",
            workingName,
        )
    } catch (error: Exception) {
        throw mapSafFailure(error)
    } ?: throw EngineBridgeException("permission_denied", "Could not create pending ZIP in selected folder")

    return PendingMediaStoreZip(docUri.toString(), targetZipName)
}

internal fun openPendingSafZipFd(
    context: Context,
    uriText: String,
): Int {
    val uri = Uri.parse(uriText)
    if (findOwnedPersistedTreeUri(context, uri) == null) {
        throw EngineBridgeException("permission_denied", "Invalid or unowned SAF ZIP URI")
    }
    val pfd = try {
        context.contentResolver.openFileDescriptor(uri, "rw")
    } catch (error: Exception) {
        throw mapSafFailure(error)
    } ?: throw EngineBridgeException("unknown", "Could not open pending SAF ZIP file descriptor")
    return pfd.detachFd()
}

internal fun publishPendingSafZip(
    context: Context,
    uriText: String,
    targetDisplayName: String?,
    expectedBytes: Long,
): PublishedMediaStoreOutput {
    if (expectedBytes <= 0L) {
        throw EngineBridgeException("engine_missing", "Pending Android ZIP output is empty")
    }
    val uri = Uri.parse(uriText)
    val treeUri = findOwnedPersistedTreeUri(context, uri)
        ?: throw EngineBridgeException("permission_denied", "Invalid or unowned SAF ZIP URI")
    val resolver = context.contentResolver

    val actualBytes = try {
        resolver.openFileDescriptor(uri, "r")?.use { pfd ->
            if (pfd.statSize >= 0L) pfd.statSize
            else FileInputStream(pfd.fileDescriptor).channel.size()
        } ?: throw IOException("Could not inspect pending SAF ZIP size")
    } catch (error: Exception) {
        throw mapSafFailure(error)
    }
    if (actualBytes != expectedBytes) {
        throw EngineBridgeException("unknown", "Pending SAF ZIP size does not match the committed archive")
    }

    val currentName = try {
        queryDocumentDisplayName(resolver, uri)
            ?: throw EngineBridgeException("engine_missing", "Pending SAF ZIP document is missing")
    } catch (error: Exception) {
        throw mapSafFailure(error)
    }

    val desiredName = targetDisplayName?.takeIf { isSafeDisplayName(it, "zip") }
        ?: currentName.removeSuffix(".part").takeIf { isSafeDisplayName(it, "zip") }
        ?: "playlist.zip"

    val finalName = try {
        val existingLower = listTreeChildNamesLower(resolver, treeUri, excludeName = currentName)
        chooseMediaStoreDisplayName(desiredName) { candidate ->
            existingLower.contains(candidate.lowercase(Locale.ROOT))
        }
    } catch (error: Exception) {
        throw mapSafFailure(error)
    }

    val finalUri = if (currentName == finalName) {
        uri
    } else {
        try {
            DocumentsContract.renameDocument(resolver, uri, finalName)
                ?: throw IOException("Could not rename completed ZIP in selected folder")
        } catch (error: Exception) {
            throw mapSafFailure(error)
        }
    }
    scanSafFileIfLocal(context, treeUri, finalName, "application/zip")
    return PublishedMediaStoreOutput(finalUri.toString(), finalName, "application/zip", actualBytes)
}

internal fun deletePendingSafZip(
    context: Context,
    uriText: String,
): Int {
    val uri = Uri.parse(uriText)
    if (findOwnedPersistedTreeUri(context, uri) == null) {
        throw EngineBridgeException("permission_denied", "Invalid or unowned SAF ZIP URI")
    }
    return try {
        if (DocumentsContract.deleteDocument(context.contentResolver, uri)) 1 else 0
    } catch (_: FileNotFoundException) {
        0
    } catch (error: Exception) {
        throw mapSafFailure(error)
    }
}

private fun mapSafFailure(error: Exception): EngineBridgeException {
    if (error is EngineBridgeException) return error
    var cause: Throwable? = error
    while (cause != null) {
        if (cause is FileNotFoundException || cause is SecurityException) {
            return EngineBridgeException("permission_denied", error.message ?: "Selected folder is inaccessible")
        }
        cause = cause.cause
    }
    return mapMediaStoreFailure(error)
}
