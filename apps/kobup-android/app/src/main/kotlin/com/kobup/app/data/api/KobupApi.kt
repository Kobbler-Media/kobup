package com.kobup.app.data.api

import com.kobup.app.data.model.AppVersion
import com.kobup.app.data.model.ApproveDeviceRequest
import com.kobup.app.data.model.CatalogItem
import com.kobup.app.data.model.CreateShareLinkRequest
import com.kobup.app.data.model.CreatedShareLink
import com.kobup.app.data.model.DeviceRegisterRequest
import com.kobup.app.data.model.DeviceRegisterResponse
import com.kobup.app.data.model.InstallEventBody
import com.kobup.app.data.model.JoinResponse
import com.kobup.app.data.model.LatestBySlugResponse
import com.kobup.app.data.model.ShareLink
import com.kobup.app.data.model.SharedApp
import com.kobup.app.data.model.VersionDownload
import okhttp3.ResponseBody
import retrofit2.Response
import retrofit2.http.Body
import retrofit2.http.DELETE
import retrofit2.http.GET
import retrofit2.http.POST
import retrofit2.http.Path
import retrofit2.http.Query
import retrofit2.http.Streaming

interface KobupApi {

    @GET("api/v1/catalog")
    suspend fun getCatalog(
        @Query("channel") channel: String? = null,
    ): List<CatalogItem>

    @GET("api/v1/projects/{slug}/latest")
    suspend fun getLatestBySlug(
        @Path("slug") slug: String,
        @Query("channel") channel: String? = null,
        @Query("sdkInt") sdkInt: Int? = null,
        @Query("abis") abis: String? = null,
    ): LatestBySlugResponse

    @Streaming
    @GET("api/v1/projects/{slug}/latest/download")
    suspend fun downloadLatest(@Path("slug") slug: String): ResponseBody

    @POST("api/v1/admin/pin-login/device")
    suspend fun approveDevice(@Body request: ApproveDeviceRequest): Response<Unit>

    @GET("api/v1/projects/{slug}/versions")
    suspend fun getVersions(
        @Path("slug") slug: String,
        @Query("channel") channel: String,
    ): List<AppVersion>

    @GET("api/v1/projects/{slug}/versions/{id}")
    suspend fun getVersion(
        @Path("slug") slug: String,
        @Path("id") id: String,
        @Query("channel") channel: String,
        @Query("sdkInt") sdkInt: Int,
        @Query("abis") abis: String,
    ): VersionDownload

    @POST("api/v1/devices/register")
    suspend fun registerDevice(@Body request: DeviceRegisterRequest): DeviceRegisterResponse

    @POST("api/v1/devices/{deviceId}/push-token")
    suspend fun registerPushToken(
        @Path("deviceId") deviceId: String,
        @Body body: Map<String, String>,
    )

    @POST("api/v1/devices/{deviceId}/heartbeat")
    suspend fun heartbeat(
        @Path("deviceId") deviceId: String,
        @Body body: Map<String, String?>,
    )

    @Streaming
    @GET("api/v1/artifacts/{artifactId}/download")
    suspend fun downloadArtifact(@Path("artifactId") artifactId: String): ResponseBody

    @GET("api/v1/artifacts/{artifactId}/dm/{minApi}")
    suspend fun downloadDexMetadata(
        @Path("artifactId") artifactId: String,
        @Path("minApi") minApi: Int,
    ): ResponseBody

    @GET("api/v1/share/{token}")
    suspend fun getSharedApp(@Path("token") token: String): SharedApp

    @POST("api/v1/share/{token}/join")
    suspend fun joinShare(@Path("token") token: String): JoinResponse

    @GET("api/v1/admin/projects/{projectId}/share-links")
    suspend fun getShareLinks(@Path("projectId") projectId: String): List<ShareLink>

    @POST("api/v1/admin/projects/{projectId}/share-links")
    suspend fun createShareLink(
        @Path("projectId") projectId: String,
        @Body request: CreateShareLinkRequest,
    ): CreatedShareLink

    @DELETE("api/v1/admin/share-links/{id}")
    suspend fun deleteShareLink(@Path("id") id: String): Response<Unit>

    @POST("api/v1/devices/{deviceId}/install-event")
    suspend fun reportInstallEvent(
        @Path("deviceId") deviceId: String,
        @Body body: InstallEventBody,
    )
}
