package dev.tessel.notify

import android.util.Base64
import java.security.MessageDigest
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSocketFactory
import javax.net.ssl.X509TrustManager

/**
 * M2c: trust exactly one server key, the PC's, pinned from the pair QR as the base64url SHA-256 of
 * its certificate's SubjectPublicKeyInfo (`X509Certificate.publicKey.encoded` is that DER). The
 * PC's certificate is self-signed and its address changes, so chain, host name and dates are not
 * checked: the key is the identity, and the TLS handshake proves the server holds it.
 *
 * Why not OkHttp `CertificatePinner` (format `sha256/<standard base64>`): it runs after the trust
 * manager on a "cleaned" chain, and cleaning a self-signed chain against a trust manager with no
 * accepted issuers fails, so it would reject the PC. This trust manager is the same SPKI check.
 */
class PinnedTrustManager(private val pin: ByteArray) : X509TrustManager {
    override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?) {
        throw CertificateException("client certificates are not used")
    }

    override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
        val leaf = chain?.firstOrNull() ?: throw CertificateException("no server certificate")
        if (!MessageDigest.isEqual(spkiSha256(leaf), pin)) {
            throw CertificateException("Tessel PC key does not match the paired key")
        }
    }

    override fun getAcceptedIssuers(): Array<X509Certificate> = arrayOf()

    companion object {
        fun spkiSha256(cert: X509Certificate): ByteArray =
            MessageDigest.getInstance("SHA-256").digest(cert.publicKey.encoded)

        /** The pair-payload form (base64url, no padding) → 32 bytes, or `null` if malformed. */
        fun decodePin(b64url: String): ByteArray? = try {
            Base64.decode(b64url.trim(), Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)
                .takeIf { it.size == 32 && b64url.trim().length == 43 }
        } catch (_: IllegalArgumentException) {
            null
        }

        /** A TLS socket factory that trusts only `tm`. */
        fun socketFactory(tm: X509TrustManager): SSLSocketFactory {
            val ctx = SSLContext.getInstance("TLS")
            ctx.init(null, arrayOf(tm), null)
            return ctx.socketFactory
        }
    }
}
