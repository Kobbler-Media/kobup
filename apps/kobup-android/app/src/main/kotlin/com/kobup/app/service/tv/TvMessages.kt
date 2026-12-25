@file:OptIn(ExperimentalSerializationApi::class)

package com.kobup.app.service.tv

import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.Serializable
import kotlinx.serialization.protobuf.ProtoNumber

// The parts of the Android TV Remote protocol (v2) that pairing and opening links need. Google
// doesn't publish it; field numbers are those of github.com/tronikos/androidtvremote2.

@Serializable
class Empty

@Serializable
class PairingMessage(
    @ProtoNumber(1) val version: Int,
    @ProtoNumber(2) val status: Int,
    @ProtoNumber(10) val request: PairingRequest? = null,
    @ProtoNumber(11) val requestAck: Empty? = null,
    @ProtoNumber(20) val options: PairingOptions? = null,
    @ProtoNumber(30) val configuration: PairingConfiguration? = null,
    @ProtoNumber(31) val configurationAck: Empty? = null,
    @ProtoNumber(40) val secret: PairingSecret? = null,
    @ProtoNumber(41) val secretAck: Empty? = null,
) {
    companion object {
        const val VERSION = 2
        const val STATUS_OK = 200
    }
}

@Serializable
class PairingRequest(
    @ProtoNumber(1) val serviceName: String,
    @ProtoNumber(2) val clientName: String,
)

@Serializable
class CodeEncoding(
    @ProtoNumber(1) val type: Int,
    @ProtoNumber(2) val length: Int,
) {
    companion object {
        const val HEXADECIMAL = 3
    }
}

@Serializable
class PairingOptions(
    @ProtoNumber(1) val inputEncodings: List<CodeEncoding> = emptyList(),
    @ProtoNumber(3) val preferredRole: Int? = null,
)

@Serializable
class PairingConfiguration(
    @ProtoNumber(1) val encoding: CodeEncoding,
    @ProtoNumber(2) val clientRole: Int,
)

@Serializable
class PairingSecret(@ProtoNumber(1) val secret: ByteArray)

@Serializable
class RemoteMessage(
    @ProtoNumber(1) val configure: RemoteConfigure? = null,
    @ProtoNumber(2) val setActive: RemoteSetActive? = null,
    @ProtoNumber(3) val error: Empty? = null,
    @ProtoNumber(8) val pingRequest: RemotePing? = null,
    @ProtoNumber(9) val pingResponse: RemotePing? = null,
    @ProtoNumber(40) val start: Empty? = null,
    @ProtoNumber(90) val openLink: RemoteOpenLink? = null,
)

@Serializable
class RemoteConfigure(
    @ProtoNumber(1) val features: Int,
    @ProtoNumber(2) val device: RemoteDevice? = null,
)

@Serializable
class RemoteDevice(
    @ProtoNumber(3) val unknown1: Int? = null,
    @ProtoNumber(4) val unknown2: String? = null,
    @ProtoNumber(5) val packageName: String? = null,
    @ProtoNumber(6) val appVersion: String? = null,
)

@Serializable
class RemoteSetActive(@ProtoNumber(1) val features: Int? = null)

@Serializable
class RemotePing(@ProtoNumber(1) val id: Int? = null)

@Serializable
class RemoteOpenLink(@ProtoNumber(1) val link: String)
