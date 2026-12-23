package dev.pluglens.app

import android.annotation.SuppressLint
import android.content.Context
import java.net.InetSocketAddress
import java.net.Socket
import java.net.URI
import java.net.URLDecoder
import java.security.MessageDigest
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import java.util.Base64
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSocket
import javax.net.ssl.X509TrustManager

/**
 * What the QR code on the PC says: where the PC is, and how both sides prove who they are.
 * Keep in step with `crates/cli/src/wifi.rs`.
 */
class Pairing private constructor(
    private val code: String,
    val host: String,
    val port: Int,
    /** Shown to the user. */
    val name: String,
    /** Proves to the PC that this phone scanned its code. */
    val token: ByteArray,
    /** SHA-256 of the PC's certificate, so nobody else on the network can pose as it. */
    private val fingerprint: ByteArray,
) {
    /** An encrypted connection that only succeeds with the PC that made the code. */
    fun connect(): Socket {
        val plain = Socket()
        try {
            plain.tcpNoDelay = true
            plain.connect(InetSocketAddress(host, port), 5000)
            plain.soTimeout = 5000
            val context = SSLContext.getInstance("TLSv1.3")
            context.init(null, arrayOf(Pinned(fingerprint)), null)
            val tls = context.socketFactory.createSocket(plain, host, port, true) as SSLSocket
            tls.enabledProtocols = arrayOf("TLSv1.3")
            tls.startHandshake()
            tls.soTimeout = 0
            return tls
        } catch (e: Exception) {
            plain.close()
            throw e
        }
    }

    /** Stricter than the usual check: only this one certificate is right. */
    @SuppressLint("CustomX509TrustManager")
    private class Pinned(private val expected: ByteArray) : X509TrustManager {
        override fun checkServerTrusted(chain: Array<X509Certificate>, type: String) {
            val found = MessageDigest.getInstance("SHA-256").digest(chain[0].encoded)
            if (!MessageDigest.isEqual(found, expected)) throw CertificateException("another computer answered")
        }

        override fun checkClientTrusted(chain: Array<X509Certificate>, type: String): Unit =
            throw CertificateException("not a server")

        override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
    }

    fun save(context: Context) = store(context).edit().putString(KEY, code).apply()

    companion object {
        private const val KEY = "pairing"

        /** Only this app can read it, and it is left out of backups. */
        private fun store(context: Context) = context.getSharedPreferences("pairing", Context.MODE_PRIVATE)

        fun load(context: Context) = store(context).getString(KEY, null)?.let(::parse)

        fun forget(context: Context) = store(context).edit().remove(KEY).apply()

        fun parse(code: String): Pairing? = runCatching {
            val uri = URI(code)
            if (uri.scheme != "pluglens" || uri.host != "pair") return null
            val items = uri.rawQuery.split('&').associate {
                it.substringBefore('=') to URLDecoder.decode(it.substringAfter('=', ""), "UTF-8")
            }
            val decoder = Base64.getUrlDecoder()
            val host = items.getValue("h")
            val port = items.getValue("p").toInt()
            val token = decoder.decode(items.getValue("t"))
            val fingerprint = decoder.decode(items.getValue("f"))
            if (host.isEmpty() || port !in 1..65535 || token.size != 32 || fingerprint.size != 32) return null
            Pairing(code, host, port, items["n"].orEmpty().ifEmpty { host }, token, fingerprint)
        }.getOrNull()
    }
}
