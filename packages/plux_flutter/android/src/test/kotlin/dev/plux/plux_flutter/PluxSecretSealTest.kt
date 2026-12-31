// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package dev.plux.plux_flutter

import java.io.File
import java.math.BigInteger
import java.security.AlgorithmParameters
import java.security.KeyFactory
import java.security.KeyPair
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import java.security.spec.ECParameterSpec
import java.security.spec.ECPoint
import java.security.spec.ECPrivateKeySpec
import java.security.spec.ECPublicKeySpec
import java.util.Base64
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

/** Seals the shared vector of schema/testdata/sealed/session.json (SEC-112). */
class PluxSecretSealTest {
    private val text = vectors().readText()

    @Test
    fun sealsTheSharedVector() {
        val envelope = Regex("\"envelope\": \"(\\{.*?\\})\"").find(text)!!.groupValues[1].replace("\\\"", "\"")
        fun member(name: String) = Regex("\"$name\":\"([^\"]*)\"").find(envelope)!!.groupValues[1]
        val bound = listOf("cell", "env", "kid", "v").joinToString(",", "{", "}") { "\"$it\":\"${member(it)}\"" }
        val content = PluxSecretSeal.Content(
            purpose = value("purpose"),
            hash = url(value("sh")),
            party = value("party"),
            device = value("device"),
            nonce = url(value("nonce")),
            time = value("time"),
        )
        val digits = value("pin").toByteArray()
        assertArrayEquals(any(value("plain")), PluxSecretSeal.plain(digits, content))
        val sealed = PluxSecretSeal.seal(
            receiver = any(value("receiverPublic")),
            info = "${value("label")} pin envelope 1".toByteArray(),
            bound = bound.toByteArray(),
            digits = digits,
            content = content,
            ephemeral = pair(any(value("ephemeralPrivate")), url(member("enc"))),
        )
        assertArrayEquals(url(member("enc")), sealed.enc)
        assertArrayEquals(url(member("ct")), sealed.ct)
    }

    @Test
    fun theThumbprintIsTheOneOfTheRequestKey() {
        val encode = Base64.getUrlEncoder().withoutPadding()::encodeToString
        assertEquals(value("thumbprint"), PluxSecretSeal.thumbprint(public(any(value("requestPublic"))), encode))
    }

    @Test
    fun aPointOffTheCurveIsRefused() {
        val point = any(value("receiverPublic")).also { it[64] = (it[64].toInt() xor 1).toByte() }
        val content = PluxSecretSeal.Content("p", ByteArray(32), "", "d", ByteArray(32), "t")
        assertThrows(IllegalArgumentException::class.java) {
            PluxSecretSeal.seal(point, ByteArray(0), ByteArray(0), "1234".toByteArray(), content)
        }
    }

    private fun value(name: String) = Regex("\"$name\": \"([^\"]*)\"").find(text)!!.groupValues[1]

    private fun url(s: String): ByteArray = Base64.getUrlDecoder().decode(s)

    /** The file writes bytes in base64; both alphabets are read. */
    private fun any(s: String) = url(s.replace('+', '-').replace('/', '_').trimEnd('='))

    private fun curve(): ECParameterSpec = AlgorithmParameters.getInstance("EC")
        .apply { init(ECGenParameterSpec("secp256r1")) }.getParameterSpec(ECParameterSpec::class.java)

    private fun public(raw: ByteArray): ECPublicKey {
        val point = ECPoint(BigInteger(1, raw.copyOfRange(1, 33)), BigInteger(1, raw.copyOfRange(33, 65)))
        return KeyFactory.getInstance("EC").generatePublic(ECPublicKeySpec(point, curve())) as ECPublicKey
    }

    private fun pair(private: ByteArray, public: ByteArray) =
        KeyPair(public(public), KeyFactory.getInstance("EC").generatePrivate(ECPrivateKeySpec(BigInteger(1, private), curve())))

    private fun vectors(): File {
        System.getenv("PLUX_VECTORS")?.let { return File(it) }
        var dir: File? = File("").absoluteFile
        while (dir != null) {
            val f = File(dir, "schema/testdata/sealed/session.json")
            if (f.exists()) return f
            dir = dir.parentFile
        }
        error("schema/testdata/sealed/session.json is not above ${File("").absolutePath}")
    }
}
