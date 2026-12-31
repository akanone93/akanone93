// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package dev.plux.plux_flutter

import java.math.BigInteger
import java.security.AlgorithmParameters
import java.security.KeyFactory
import java.security.KeyPair
import java.security.KeyPairGenerator
import java.security.MessageDigest
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import java.security.spec.ECParameterSpec
import java.security.spec.ECPoint
import java.security.spec.ECPublicKeySpec
import javax.crypto.Cipher
import javax.crypto.KeyAgreement
import javax.crypto.Mac
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

/**
 * Seals a secret that was typed into [PluxSecretInput] (SEC-112, ADR-0152): HPKE base mode of
 * RFC 9180 with DHKEM(P-256, HKDF-SHA256), HKDF-SHA256 and AES-256-GCM. The secret stays in one
 * array, which the caller overwrites; every buffer that held it here is overwritten too.
 */
internal object PluxSecretSeal {
    /** The size of the sealed content, so that it shows nothing about the secret. */
    const val PLAIN = 512

    private val KEM = "KEM".toByteArray() + byteArrayOf(0, 0x10)
    private val SUITE = "HPKE".toByteArray() + byteArrayOf(0, 0x10, 0, 1, 0, 2)
    private val VERSION = "HPKE-v1".toByteArray()

    /** What is sealed beside the secret. [nonce] and [hash] are bytes, the rest is text. */
    class Content(
        val purpose: String,
        val hash: ByteArray,
        val party: String,
        val device: String,
        val nonce: ByteArray,
        val time: String,
    )

    /** The encapsulated key and the sealed content. */
    class Sealed(val enc: ByteArray, val ct: ByteArray)

    /** Seals [digits] with [content] to [receiver], an uncompressed P-256 point. */
    fun seal(
        receiver: ByteArray,
        info: ByteArray,
        bound: ByteArray,
        digits: ByteArray,
        content: Content,
        ephemeral: KeyPair = freshKey(),
    ): Sealed {
        val plain = plain(digits, content)
        try {
            val enc = point(ephemeral.public as ECPublicKey)
            val agreement = KeyAgreement.getInstance("ECDH")
            agreement.init(ephemeral.private)
            agreement.doPhase(publicKey(receiver), true)
            val dh = agreement.generateSecret()
            val shared = expand(KEM, extract(KEM, ByteArray(0), "eae_prk", dh), "shared_secret", enc + receiver, 32)
            dh.fill(0)
            val context = byteArrayOf(0) + extract(SUITE, ByteArray(0), "psk_id_hash", ByteArray(0)) +
                extract(SUITE, ByteArray(0), "info_hash", info)
            val secret = extract(SUITE, shared, "secret", ByteArray(0))
            shared.fill(0)
            val key = expand(SUITE, secret, "key", context, 32)
            val nonce = expand(SUITE, secret, "base_nonce", context, 12)
            secret.fill(0)
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            cipher.init(Cipher.ENCRYPT_MODE, SecretKeySpec(key, "AES"), GCMParameterSpec(128, nonce))
            key.fill(0)
            cipher.updateAAD(bound)
            return Sealed(enc, cipher.doFinal(plain))
        } finally {
            plain.fill(0)
        }
    }

    /**
     * Deterministic CBOR (RFC 8949 section 4.2) after its length in two bytes, filled to [PLAIN]
     * bytes. The names are in the order of their encoded bytes: the shorter first.
     */
    fun plain(digits: ByteArray, c: Content): ByteArray {
        val out = ByteArray(PLAIN)
        var at = 2
        fun head(major: Int, n: Int) {
            require(n < 256) { "a member is too long" }
            if (n < 24) {
                out[at++] = (major shl 5 or n).toByte()
            } else {
                out[at++] = (major shl 5 or 24).toByte()
                out[at++] = n.toByte()
            }
        }
        fun put(major: Int, value: ByteArray) {
            head(major, value.size)
            require(at + value.size <= PLAIN) { "the content is too long" }
            value.copyInto(out, at)
            at += value.size
        }
        fun name(s: String) = put(3, s.toByteArray(Charsets.UTF_8))
        head(5, 7)
        name("sh"); put(2, c.hash)
        name("pin"); put(3, digits)
        name("time"); put(3, c.time.toByteArray(Charsets.UTF_8))
        name("nonce"); put(2, c.nonce)
        name("party"); put(3, c.party.toByteArray(Charsets.UTF_8))
        name("device"); put(3, c.device.toByteArray(Charsets.UTF_8))
        name("purpose"); put(3, c.purpose.toByteArray(Charsets.UTF_8))
        val n = at - 2
        out[0] = (n shr 8).toByte()
        out[1] = n.toByte()
        return out
    }

    /** The RFC 7638 thumbprint of [key]; [base64url] encodes without padding. */
    fun thumbprint(key: ECPublicKey, base64url: (ByteArray) -> String): String {
        val x = base64url(fixed(key.w.affineX))
        val y = base64url(fixed(key.w.affineY))
        val members = """{"crv":"P-256","kty":"EC","x":"$x","y":"$y"}"""
        return base64url(MessageDigest.getInstance("SHA-256").digest(members.toByteArray()))
    }

    private fun freshKey(): KeyPair =
        KeyPairGenerator.getInstance("EC").apply { initialize(ECGenParameterSpec("secp256r1")) }.generateKeyPair()

    private fun publicKey(raw: ByteArray): ECPublicKey {
        require(raw.size == 65 && raw[0] == 4.toByte()) { "receiver" }
        val curve = AlgorithmParameters.getInstance("EC")
            .apply { init(ECGenParameterSpec("secp256r1")) }
            .getParameterSpec(ECParameterSpec::class.java)
        val x = BigInteger(1, raw.copyOfRange(1, 33))
        val y = BigInteger(1, raw.copyOfRange(33, 65))
        val p = (curve.curve.field as java.security.spec.ECFieldFp).p
        // A point off the curve would leak the ephemeral key.
        require(x < p && y < p && y.pow(2).mod(p) == (x.pow(3) + curve.curve.a * x + curve.curve.b).mod(p)) { "receiver" }
        return KeyFactory.getInstance("EC").generatePublic(ECPublicKeySpec(ECPoint(x, y), curve)) as ECPublicKey
    }

    private fun point(key: ECPublicKey): ByteArray =
        byteArrayOf(4) + fixed(key.w.affineX) + fixed(key.w.affineY)

    private fun fixed(v: BigInteger): ByteArray {
        val raw = v.toByteArray()
        val out = ByteArray(32)
        val from = maxOf(0, raw.size - 32)
        raw.copyInto(out, 32 - (raw.size - from), from)
        return out
    }

    private fun mac(key: ByteArray, vararg parts: ByteArray): ByteArray {
        val m = Mac.getInstance("HmacSHA256")
        m.init(SecretKeySpec(if (key.isEmpty()) ByteArray(32) else key, "HmacSHA256"))
        for (p in parts) m.update(p)
        return m.doFinal()
    }

    private fun extract(id: ByteArray, salt: ByteArray, label: String, ikm: ByteArray) =
        mac(salt, VERSION, id, label.toByteArray(), ikm)

    private fun expand(id: ByteArray, prk: ByteArray, label: String, info: ByteArray, n: Int): ByteArray {
        val size = byteArrayOf((n shr 8).toByte(), n.toByte())
        return mac(prk, size, VERSION, id, label.toByteArray(), info, byteArrayOf(1)).copyOf(n)
    }
}
