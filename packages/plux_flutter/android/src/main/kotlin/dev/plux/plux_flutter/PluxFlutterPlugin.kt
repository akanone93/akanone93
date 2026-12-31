// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package dev.plux.plux_flutter

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import io.flutter.embedding.engine.plugins.FlutterPlugin
import io.flutter.embedding.engine.plugins.activity.ActivityAware
import io.flutter.embedding.engine.plugins.activity.ActivityPluginBinding
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import io.flutter.plugin.common.StandardMethodCodec
import java.io.File
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * The platform services of the Plux runtime (ADR-0029): where the release
 * store lives, and secrets kept encrypted under an Android Keystore key, so
 * that no secret is ever written in the clear. The device keys live in
 * [PluxKeys] (SEC-001), the key that wraps the encrypted stores' data keys
 * in [PluxDataKeys] (SEC-073), the Play Integrity attestation in [PluxAttestation]
 * (SEC-003), the pinned HTTP/2 client of the Plux server in [PluxPinnedHttp]
 * (SEC-041), the opt-in background sync in [PluxBackgroundSync] (SYN-014). The device actions that need the platform, the share
 * sheet, permission prompts, the biometric prompt and the protection of the
 * screen for secure pages, run here too (SEC-080, SEC-091, SEC-094). Bundle data never crosses these channels.
 */
class PluxFlutterPlugin : FlutterPlugin, ActivityAware, MethodChannel.MethodCallHandler {
    private lateinit var channel: MethodChannel
    private lateinit var secrets: MethodChannel
    private lateinit var context: Context
    private lateinit var device: PluxDevice
    private lateinit var keys: PluxKeys
    private lateinit var dataKeys: PluxDataKeys
    private lateinit var attestation: PluxAttestation
    private lateinit var http: PluxPinnedHttp
    private lateinit var sms: PluxSmsConsent
    private lateinit var background: PluxBackgroundSync
    private var activityBinding: ActivityPluginBinding? = null

    /** Whether this engine's runtime holds [PluxSyncLock]; an engine that dies lets go of it. */
    @Volatile private var holdsSyncLock = false

    override fun onAttachedToActivity(binding: ActivityPluginBinding) {
        activityBinding = binding
        device.activity = binding.activity
        keys.activity = binding.activity
        sms.activity = binding.activity
        binding.addRequestPermissionsResultListener(device)
        binding.addActivityResultListener(sms)
    }

    override fun onDetachedFromActivityForConfigChanges() = onDetachedFromActivity()

    override fun onReattachedToActivityForConfigChanges(binding: ActivityPluginBinding) =
        onAttachedToActivity(binding)

    override fun onDetachedFromActivity() {
        activityBinding?.removeRequestPermissionsResultListener(device)
        activityBinding?.removeActivityResultListener(sms)
        sms.detach()
        activityBinding = null
        device.activity = null
        keys.activity = null
    }

    override fun onAttachedToEngine(binding: FlutterPlugin.FlutterPluginBinding) {
        context = binding.applicationContext
        loadNative()
        device = PluxDevice(context)
        keys = PluxKeys()
        dataKeys = PluxDataKeys()
        attestation = PluxAttestation(context)
        http = PluxPinnedHttp(context)
        sms = PluxSmsConsent()
        background = PluxBackgroundSync(context)
        channel = MethodChannel(binding.binaryMessenger, CHANNEL)
        channel.setMethodCallHandler(this)
        // Beside the main thread, which lays out the window while an app
        // starts and reads its security settings (NFR-001).
        val queue = binding.binaryMessenger.makeBackgroundTaskQueue()
        secrets = MethodChannel(binding.binaryMessenger, SECRETS_CHANNEL, StandardMethodCodec.INSTANCE, queue)
        secrets.setMethodCallHandler(::onSecretCall)
        binding.platformViewRegistry.registerViewFactory(
            "dev.plux/secret_input",
            PluxSecretInputFactory(binding.binaryMessenger) { activityBinding?.activity },
        )
    }

    override fun onDetachedFromEngine(binding: FlutterPlugin.FlutterPluginBinding) {
        channel.setMethodCallHandler(null)
        secrets.setMethodCallHandler(null)
        releaseSyncLock()
        keys.close()
        dataKeys.close()
        http.close()
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        try {
            when (call.method) {
                "storageDirectory" -> result.success(storageDirectory())
                "keyCreate", "keyPublic", "keySign", "keyAgree", "keyEphemeralAgree", "keyDelete" -> keys.handle(call, result)
                "dataKeyWrap", "dataKeyUnwrap" -> dataKeys.handle(call, result)
                "keySignAuth" -> keys.handleAuth(call, result)
                "attestationSupported", "integrityToken" -> attestation.handle(call, result)
                "httpOpen", "httpRead", "httpClose" -> http.handle(call, result)
                "smsConsent", "smsConsentCancel" -> sms.handle(call, result)
                "backgroundSyncSchedule", "backgroundSyncCancel" -> background.handle(call, result)
                "syncLock.tryAcquire" -> {
                    val acquired = PluxSyncLock.tryAcquire()
                    if (acquired) holdsSyncLock = true
                    result.success(acquired)
                }
                "syncLock.release" -> {
                    releaseSyncLock()
                    result.success(null)
                }
                "share" -> device.share(call, result)
                "dial" -> device.dial(call, result)
                "permissionRequest" -> device.requestPermission(call, result)
                "secureScreen" -> device.secureScreen(call, result)
                "confirmationGuard" -> device.confirmationGuard(call, result)
                "confirmationWatched" -> device.confirmationWatched(result)
                "phoneHints" -> result.success(device.phoneHints())
                "biometricAuth" -> device.biometricAuth(call, result)
                else -> result.notImplemented()
            }
        } catch (e: Exception) {
            result.error("PLUX_PLATFORM", e.javaClass.simpleName, null)
        }
    }

    /**
     * Serves the secrets on their queue. One at a time in the whole process:
     * another engine, such as the background sync's, has a queue of its own,
     * and two of them must neither make the key twice nor write one file.
     */
    private fun onSecretCall(call: MethodCall, result: MethodChannel.Result) {
        try {
            val value = synchronized(SECRETS_LOCK) {
                when (call.method) {
                    "secretRead" -> readSecret(name(call))
                    "secretWrite" -> {
                        writeSecret(name(call), call.argument<String>("value") ?: "")
                        null
                    }
                    "secretDelete" -> {
                        secretFile(name(call)).delete()
                        null
                    }
                    else -> return result.notImplemented()
                }
            }
            result.success(value)
        } catch (e: Exception) {
            result.error("PLUX_PLATFORM", e.javaClass.simpleName, null)
        }
    }

    /** Frees the sync lock if this engine took it; a lock another engine holds stays. */
    private fun releaseSyncLock() {
        if (holdsSyncLock) {
            holdsSyncLock = false
            PluxSyncLock.release()
        }
    }

    /** Not backed up: releases are re-downloaded, never restored onto another device. */
    private fun storageDirectory(): String = File(context.noBackupFilesDir, "plux").absolutePath

    private fun name(call: MethodCall): String {
        val n = call.argument<String>("name") ?: throw IllegalArgumentException("name")
        require(NAME.matches(n)) { "name" }
        return n
    }

    private fun secretFile(name: String): File =
        File(File(context.noBackupFilesDir, "plux-secrets").apply { mkdirs() }, "$name.bin")

    private fun key(): SecretKey {
        val store = KeyStore.getInstance(KEYSTORE).apply { load(null) }
        (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
        generator.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return generator.generateKey()
    }

    private fun writeSecret(name: String, value: String) {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val sealed = cipher.iv + cipher.doFinal(value.toByteArray(Charsets.UTF_8))
        val target = secretFile(name)
        val tmp = File(target.parentFile, "$name.tmp")
        tmp.outputStream().use { out ->
            out.write(sealed)
            out.fd.sync()
        }
        if (!tmp.renameTo(target)) throw IllegalStateException("rename")
    }

    private fun readSecret(name: String): String? {
        val f = secretFile(name)
        if (!f.exists()) return null
        val sealed = f.readBytes()
        if (sealed.size < IV_BYTES) return null
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, sealed, 0, IV_BYTES))
        return String(cipher.doFinal(sealed, IV_BYTES, sealed.size - IV_BYTES), Charsets.UTF_8)
    }

    /**
     * Loads `plux_native`, whose `JNI_OnLoad` keeps the Java VM so that the
     * library can reach `javax.crypto` for AES-GCM from any isolate thread
     * (SEC-073, ADR-0058). Where the library is absent, the runtime falls
     * back to its own AES-GCM, and asks the channel for the directory that
     * the library hands to Dart otherwise.
     */
    private fun loadNative() {
        try {
            System.loadLibrary("plux_native")
            PluxNative.setStorageDirectory(storageDirectory().toByteArray(Charsets.UTF_8))
        } catch (e: UnsatisfiedLinkError) {
            // Dart checks what the library offers before it uses it.
        }
    }

    private companion object {
        const val CHANNEL = "dev.plux/runtime"
        const val SECRETS_CHANNEL = "dev.plux/secrets"
        val SECRETS_LOCK = Any()
        const val KEYSTORE = "AndroidKeyStore"
        const val ALIAS = "dev.plux.secrets"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val IV_BYTES = 12
        val NAME = Regex("^[a-z0-9._-]{1,64}$")
    }
}
