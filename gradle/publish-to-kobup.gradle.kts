// Kobup publish helper. Apply from an Android app module's build.gradle.kts:
//   apply(from = "/path/to/kobup/gradle/publish-to-kobup.gradle.kts")
//
// Needs .kobup.json (server, projectSlug, projectName, packageName, channel) and
// version.properties (versionCode, versionName) in the root project, and KOBUP_TOKEN in
// the environment or the root project's .env.
//
// With a "github" object in .kobup.json ({"repo": "owner/name", "user": "<gh account>",
// "tagPrefix": "v"}) the same APKs also go up as a GitHub release, tagged at the commit they
// were built from, via the `gh` CLI. GH_TOKEN wins over `gh auth token -u <user>`.
// A project can attach more files to that release: set `kobupGithubExtraTasks` (comma-separated
// task paths, built after the version bump) and `kobupGithubExtraDir` (root-relative directory
// whose files are attached) as extra properties before applying this script.
//
// The changelog is the commits since the last published version, whose hash versionName ends in, or
// RELEASE_NOTES from the environment. It goes to kobup and into the GitHub release.
//
// Usage: ./gradlew :app:publishToKobup
//
// Kotlin rather than Groovy: Gradle's Groovy cannot compile a script on a newer JDK than
// it knows, and fails the whole build at configuration time when it tries.

tasks.register("publishToKobup") {
    // Read here, not in the action: an action that touches the script object cannot be stored in
    // the configuration cache, and apps applying this script may run with it on.
    val publishRootDir: File = rootDir
    val publishModulePath: String = project.path
    val publishApkDir: File = layout.buildDirectory.dir("outputs/apk/release").get().asFile
    val githubExtraTasks: List<String> = (findProperty("kobupGithubExtraTasks") as? String)
        ?.split(',')?.map { it.trim() }?.filter { it.isNotEmpty() }.orEmpty()
    val githubExtraDir: File? = (findProperty("kobupGithubExtraDir") as? String)?.let { File(rootDir, it) }

    doLast {
        fun run(vararg cmd: String): Pair<Int, String> {
            val p = ProcessBuilder(*cmd).directory(publishRootDir).redirectErrorStream(true).start()
            val out = p.inputStream.bufferedReader().readText().trim()
            return p.waitFor() to out
        }

        val dirtyKt = run("git", "status", "--porcelain", "--", "*.kt", "**/*.kt").second
        if (dirtyKt.isNotBlank()) {
            throw GradleException("Uncommitted .kt changes — commit or stash before publishing:\n$dirtyKt")
        }

        val dotEnv = File(publishRootDir, ".env").takeIf { it.exists() }?.readLines().orEmpty()
        val token = System.getenv("KOBUP_TOKEN")
            ?: dotEnv.firstOrNull { it.startsWith("KOBUP_TOKEN=") }?.substringAfter("=")?.trim()?.takeIf { it.isNotEmpty() }
            ?: throw GradleException("KOBUP_TOKEN not set. Add it to .env or export it (a CI token from the Kobup web admin).")

        val configFile = File(publishRootDir, ".kobup.json")
        if (!configFile.exists()) throw GradleException("Missing .kobup.json in ${publishRootDir.absolutePath}")
        @Suppress("UNCHECKED_CAST")
        val config = groovy.json.JsonSlurper().parseText(configFile.readText()) as Map<String, Any?>
        val server = config["server"] as String
        val slug = config["projectSlug"] as String
        val projectName = config["projectName"] as? String ?: slug
        val packageName = config["packageName"] as? String ?: ""
        val channel = config["channel"] as? String ?: "stable"

        val gitHash = run("git", "rev-parse", "--short=7", "HEAD").second
        val gitSha = run("git", "rev-parse", "HEAD").second

        @Suppress("UNCHECKED_CAST")
        val github = config["github"] as? Map<String, Any?>
        val githubRepo = github?.get("repo") as? String
        val githubToken = github?.let {
            // The release tags HEAD on the remote, so a commit that only exists here would
            // publish to kobup and then fail on GitHub.
            if (run("git", "branch", "-r", "--contains", "HEAD").second.isBlank()) {
                throw GradleException("HEAD $gitHash is not on any remote branch — push before publishing a GitHub release")
            }
            val user = it["user"] as? String
            System.getenv("GH_TOKEN")?.takeIf { t -> t.isNotBlank() }
                ?: run(*(listOf("gh", "auth", "token") + (user?.let { u -> listOf("-u", u) } ?: emptyList())).toTypedArray())
                    .let { (exit, out) -> if (exit == 0 && out.isNotBlank()) out else throw GradleException("gh auth token failed:\n$out") }
        }

        val propsFile = File(publishRootDir, "version.properties")
        if (!propsFile.exists()) throw GradleException("Missing version.properties in ${publishRootDir.absolutePath}")
        val original = propsFile.readText()
        val lines = propsFile.readLines().toMutableList()
        val codeIdx = lines.indexOfFirst { it.startsWith("versionCode=") }
        val nameIdx = lines.indexOfFirst { it.startsWith("versionName=") }
        val oldCode = lines[codeIdx].substringAfter("=").trim().toInt()
        val oldName = lines[nameIdx].substringAfter("=").trim()
        val newCode = oldCode + 1
        val parts = oldName.substringBefore("+").split(".").toMutableList()
        if (parts.size == 3) parts[2] = (parts[2].toIntOrNull()?.plus(1) ?: 0).toString()
        val newName = "${parts.joinToString(".")}+$gitHash"
        lines[codeIdx] = "versionCode=$newCode"
        lines[nameIdx] = "versionName=$newName"
        propsFile.writeText(lines.joinToString("\n") + "\n")
        logger.lifecycle("Bumped version: $oldName ($oldCode) → $newName ($newCode)")

        val notes = System.getenv("RELEASE_NOTES")?.takeIf { it.isNotBlank() } ?: run {
            val lastHash = oldName.substringAfter("+", "")
            // Only this app's directory: the repository may hold other things.
            val (logExit, log) = run("git", "log", "--no-merges", "--format=- %s", "$lastHash..HEAD", "--", ".")
            if (lastHash.isEmpty() || logExit != 0) "" else log.lines().filterNot { it.startsWith("- Release ") }.joinToString("\n")
        }
        logger.lifecycle(if (notes.isBlank()) "No changelog for this release." else "Changelog:\n$notes")

        fun fail(message: String): Nothing {
            propsFile.writeText(original)
            throw GradleException(message)
        }

        publishApkDir.listFiles()?.filter { it.name.endsWith(".apk") }?.forEach { it.delete() }
        logger.lifecycle("Building release APK(s)...")
        val (buildExit, buildOutput) = run(File(publishRootDir, "gradlew").absolutePath, "$publishModulePath:assembleRelease")
        if (buildExit != 0) fail("assembleRelease failed:\n$buildOutput")

        val apks = publishApkDir.listFiles()?.filter { it.name.endsWith(".apk") }.orEmpty()
        // Without a keystore the release build quietly comes out unsigned, and no device
        // can install it.
        val unsigned = apks.filter { it.name.endsWith("-unsigned.apk") }
        if (unsigned.isNotEmpty()) fail("Refusing to publish unsigned APK: ${unsigned.joinToString { it.name }}")
        if (apks.isEmpty()) fail("No release APK in ${publishApkDir.absolutePath}")

        val extraAssets = if (githubRepo == null || githubExtraTasks.isEmpty()) emptyList() else {
            githubExtraDir?.deleteRecursively()
            logger.lifecycle("Building GitHub release extras: ${githubExtraTasks.joinToString()}")
            val (extraExit, extraOutput) = run(File(publishRootDir, "gradlew").absolutePath, *githubExtraTasks.toTypedArray())
            if (extraExit != 0) fail("${githubExtraTasks.joinToString()} failed:\n$extraOutput")
            githubExtraDir?.listFiles()?.filter { it.isFile }.orEmpty()
                .ifEmpty { fail("${githubExtraTasks.joinToString()} left nothing in $githubExtraDir") }
        }

        // The baseline profile as dex metadata, one per API band, so the installer can have
        // ART compile the app at install time rather than leave it on the JIT.
        val outputMetadata = File(publishApkDir, "output-metadata.json")
        val dmFields = if (!outputMetadata.exists()) emptyList() else {
            @Suppress("UNCHECKED_CAST")
            val bands = (groovy.json.JsonSlurper().parseText(outputMetadata.readText()) as Map<String, Any?>)["baselineProfiles"]
                as? List<Map<String, Any?>> ?: emptyList()
            bands.flatMap { band ->
                val dm = (band["baselineProfiles"] as? List<*>)?.firstOrNull()?.let { File(publishApkDir, it.toString()) }
                if (dm?.exists() == true) listOf("-F", "dm_${band["minApi"]}=@${dm.absolutePath}") else emptyList()
            }
        }

        logger.lifecycle("Ensuring project '$slug' exists on $server...")
        run(
            "curl", "-s", "-X", "POST", "$server/api/v1/admin/projects",
            "-H", "Authorization: Bearer $token",
            "-H", "Content-Type: application/json",
            "-d", """{"slug":"$slug","name":"$projectName","packageName":"$packageName"}""",
        )

        // ABI splits go up in one request: the server files them under one release and
        // hands each device the smallest APK its ABIs can run.
        val notesFile = File(publishApkDir, "release-notes.md").apply { writeText(notes) }
        // `<` sends the file as a plain field; the text itself could start with a character curl acts on.
        val notesField = if (notes.isBlank()) emptyList() else listOf("-F", "release_notes=<${notesFile.absolutePath}")
        val apkFields = apks.flatMap { listOf("-F", "apk=@${it.absolutePath}") }
        logger.lifecycle("Publishing ${apks.joinToString { it.name }} (v$newName code $newCode) with ${dmFields.size / 2} profile(s) to $server")
        val (uploadExit, uploadOutput) = run(
            *arrayOf(
                "curl", "-s", "-f", "-X", "POST", "$server/api/v1/ci/projects/$slug/release",
                "-H", "Authorization: Bearer $token",
                "-F", "channel=$channel",
                "-F", "publish=true",
            ) + notesField + apkFields + dmFields,
        )
        if (uploadExit != 0) fail("Kobup publish failed (exit $uploadExit):\n$uploadOutput")
        logger.lifecycle("Published successfully:\n$uploadOutput")

        run("curl", "-s", "-X", "POST", "$server/api/v1/ci/projects/$slug/push-refresh", "-H", "Authorization: Bearer $token")
        logger.lifecycle("Push refresh sent to devices.")

        if (githubRepo != null && githubToken != null) {
            val version = newName.substringBefore("+")
            val tag = "${github["tagPrefix"] as? String ?: "v"}$version"
            val assetDir = File(publishApkDir, "github").apply { deleteRecursively(); mkdirs() }
            val assets = apks.map { apk ->
                val variant = apk.name.removeSuffix("-release.apk").substringAfter("-", "")
                val name = if (variant.isEmpty()) "$slug-$version.apk" else "$slug-$version-$variant.apk"
                apk.copyTo(File(assetDir, name)).absolutePath
            } + extraAssets.map { it.absolutePath }
            val notesArgs = if (notes.isBlank()) listOf("--generate-notes") else listOf("--notes-file", notesFile.absolutePath)
            logger.lifecycle("Creating GitHub release $tag on $githubRepo...")
            // Over git, not `gh --target`: the API refuses to create a tag on a commit that
            // touches .github/workflows unless the token carries the `workflow` scope.
            val tagRef = "$gitSha:refs/tags/$tag"
            val (tagExit, tagOutput) = run("git", "push", "git@github.com:$githubRepo.git", tagRef)
            if (tagExit != 0) {
                throw GradleException("Published to kobup, but pushing tag $tag failed. Retry with:\n  git push git@github.com:$githubRepo.git $tagRef\n  gh release create $tag -R $githubRepo --verify-tag ${notesArgs.joinToString(" ")} ${assets.joinToString(" ")}\n$tagOutput")
            }
            val gh = ProcessBuilder(
                listOf(
                    "gh", "release", "create", tag, "-R", githubRepo,
                    "--verify-tag", "--title", "$projectName $newName",
                ) + notesArgs + assets,
            ).directory(publishRootDir).redirectErrorStream(true)
            gh.environment()["GH_TOKEN"] = githubToken
            val proc = gh.start()
            val ghOutput = proc.inputStream.bufferedReader().readText().trim()
            // Kobup already has this release and version.properties stays bumped, so only the
            // GitHub half needs redoing.
            if (proc.waitFor() != 0) {
                throw GradleException("Published to kobup, but the GitHub release failed. Retry with:\n  gh release create $tag -R $githubRepo --verify-tag ${notesArgs.joinToString(" ")} ${assets.joinToString(" ")}\n$ghOutput")
            }
            logger.lifecycle("GitHub release: $ghOutput")
        }
    }
}
