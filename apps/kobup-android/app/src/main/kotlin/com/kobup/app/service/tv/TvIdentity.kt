package com.kobup.app.service.tv

import android.annotation.SuppressLint
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.net.Socket
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.Principal
import java.security.PrivateKey
import java.security.cert.X509Certificate
import java.util.UUID
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLEngine
import javax.net.ssl.X509ExtendedKeyManager
import javax.net.ssl.X509TrustManager
import javax.security.auth.x500.X500Principal

private const val KEYSTORE = "AndroidKeyStore"
private const val ALIAS = "tv_remote"

/** The certificate a TV knows this phone by once paired. */
class TvIdentity(private val key: PrivateKey, val certificate: X509Certificate) {

    fun sslContext(): SSLContext = SSLContext.getInstance("TLS").apply {
        init(arrayOf(OwnKey()), arrayOf(AnyTv()), null)
    }

    private inner class OwnKey : X509ExtendedKeyManager() {
        override fun chooseClientAlias(types: Array<String>?, issuers: Array<Principal>?, socket: Socket?) = ALIAS
        override fun chooseEngineClientAlias(types: Array<String>?, issuers: Array<Principal>?, engine: SSLEngine?) =
            ALIAS
        override fun getClientAliases(type: String?, issuers: Array<Principal>?) = arrayOf(ALIAS)
        override fun getServerAliases(type: String?, issuers: Array<Principal>?): Array<String>? = null
        override fun chooseServerAlias(type: String?, issuers: Array<Principal>?, socket: Socket?): String? = null
        override fun getCertificateChain(alias: String?) = arrayOf(certificate)
        override fun getPrivateKey(alias: String?) = key
    }

    // TVs sign their own certificates. The code on the screen is what proves which TV this is:
    // it is derived from both certificates.
    @SuppressLint("CustomX509TrustManager", "TrustAllX509TrustManager")
    private class AnyTv : X509TrustManager {
        override fun checkClientTrusted(chain: Array<X509Certificate>?, authType: String?) = Unit
        override fun checkServerTrusted(chain: Array<X509Certificate>?, authType: String?) = Unit
        override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
    }

    companion object {
        fun load(): TvIdentity {
            val store = KeyStore.getInstance(KEYSTORE).apply { load(null) }
            if (!store.containsAlias(ALIAS)) generate()
            return TvIdentity(
                store.getKey(ALIAS, null) as PrivateKey,
                store.getCertificate(ALIAS) as X509Certificate,
            )
        }

        private fun generate() {
            // TLS hashes and pads by itself for some signatures, hence NONE.
            val spec = KeyGenParameterSpec.Builder(
                ALIAS,
                KeyProperties.PURPOSE_SIGN or KeyProperties.PURPOSE_DECRYPT,
            )
                .setKeySize(2048)
                // Pairing a phone makes a TV forget any other with the same subject.
                .setCertificateSubject(X500Principal("CN=Kobup ${UUID.randomUUID()}"))
                .setDigests(
                    KeyProperties.DIGEST_NONE,
                    KeyProperties.DIGEST_SHA256,
                    KeyProperties.DIGEST_SHA384,
                    KeyProperties.DIGEST_SHA512,
                )
                .setSignaturePaddings(
                    KeyProperties.SIGNATURE_PADDING_RSA_PKCS1,
                    KeyProperties.SIGNATURE_PADDING_RSA_PSS,
                )
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .build()
            KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_RSA, KEYSTORE)
                .apply { initialize(spec) }
                .generateKeyPair()
        }
    }
}
