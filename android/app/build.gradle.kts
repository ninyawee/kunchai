// The kunchai app: the Kotlin shell, the JNI library over crates/ffi, and the lexicon as an
// asset. One `./gradlew assembleDebug` runs cargo for both (see "Rust" below).
import java.security.MessageDigest
import java.util.Properties
import javax.inject.Inject
import org.gradle.process.ExecOperations

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.compose)
}

android {
    namespace = "org.saacoop.kunchai"
    compileSdk = 35
    ndkVersion = libs.versions.ndk.get()

    defaultConfig {
        applicationId = "org.saacoop.kunchai"
        minSdk = 26
        targetSdk = 35
        versionCode = 1
        versionName = "0.1.0"
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
        // The bridge test (src/androidTest) is a bare Instrumentation: no test library.
        testInstrumentationRunner = "org.saacoop.kunchai.BridgeTest"
    }

    buildTypes {
        debug {
            applicationIdSuffix = ".debug"
        }
        release {
            isMinifyEnabled = false
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }
    buildFeatures {
        compose = true
        // BuildConfig.DEBUG turns on the key dump the emulator tests read.
        buildConfig = true
    }
    externalNativeBuild {
        cmake {
            path = file("src/main/cpp/CMakeLists.txt")
            version = libs.versions.cmake.get()
        }
    }
    lint {
        abortOnError = true
        warningsAsErrors = true
        // The versions are the user's other app's on purpose (gradle/libs.versions.toml).
        disable += "GradleDependency"
        informational += "AndroidGradlePluginVersion"
    }
}

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.kotlinx.coroutines.android)
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.material3)
    testImplementation(libs.junit)
}

// ---- Rust ---------------------------------------------------------------------------------
//
// cargo builds from the repository root, so rust-toolchain.toml picks the toolchain, and it
// tracks its own sources: the tasks always run and cargo decides what to rebuild. Which cargo:
// the Gradle property `kunchai.cargo` (-P, ~/.gradle/gradle.properties or the uncommitted
// android/local.properties), else $CARGO, else `cargo` on the PATH. CARGO_NET_OFFLINE set to
// true in the environment keeps cargo off the network.

val repoRoot: File = rootProject.projectDir.parentFile
val localProperties = Properties().apply {
    val file = rootProject.file("local.properties")
    if (file.isFile) file.inputStream().use { load(it) }
}
val cargoCommand: String = providers.gradleProperty("kunchai.cargo").orNull
    ?: localProperties.getProperty("kunchai.cargo")
    ?: providers.environmentVariable("CARGO").orNull
    ?: "cargo"

/** Runs cargo with [arguments] in the repository root. */
abstract class Cargo : DefaultTask() {
    @get:Inject abstract val exec: ExecOperations
    @get:Input abstract val cargo: Property<String>
    @get:Input abstract val arguments: ListProperty<String>
    @get:Internal abstract val root: DirectoryProperty

    init {
        outputs.upToDateWhen { false }
    }

    @TaskAction
    fun run() {
        exec.exec {
            executable = cargo.get()
            args(arguments.get())
            workingDir = root.get().asFile
        }
    }
}

// The static library of crates/ffi for each ABI; src/main/cpp/CMakeLists.txt links it.
val abiTriples = mapOf("arm64-v8a" to "aarch64-linux-android", "x86_64" to "x86_64-linux-android")
val cargoFfi = abiTriples.map { (abi, triple) ->
    tasks.register<Cargo>("cargoFfi-$abi") {
        description = "cargo build --release -p kunchai-ffi --target $triple"
        cargo.set(cargoCommand)
        root.set(repoRoot)
        arguments.set(listOf("build", "--release", "--locked", "-p", "kunchai-ffi", "--target", triple))
    }
}
tasks.matching { it.name.startsWith("buildCMake") }.configureEach { dependsOn(cargoFfi) }

/**
 * Builds lexicon.bin from data/sources with kunchai-lexgen into assets/lexicon/, with
 * data/LICENSE, data/ATTRIBUTION.md and lexicon.sha256 (which tells the app its copy is stale).
 */
abstract class Lexicon : DefaultTask() {
    @get:Inject abstract val exec: ExecOperations
    @get:Input abstract val cargo: Property<String>
    @get:Internal abstract val root: DirectoryProperty
    @get:InputFiles @get:PathSensitive(PathSensitivity.RELATIVE) abstract val sources: ConfigurableFileCollection
    @get:OutputDirectory abstract val outputDir: DirectoryProperty

    @TaskAction
    fun run() {
        val repo = root.get().asFile
        val dir = outputDir.get().asFile.resolve("lexicon")
        dir.deleteRecursively()
        dir.mkdirs()
        val lexicon = dir.resolve("lexicon.bin")
        exec.exec {
            executable = cargo.get()
            args(
                "run", "--release", "--locked", "-p", "kunchai-lexgen", "--", "build",
                "--sources", repo.resolve("data/sources").path, "--out", lexicon.path,
            )
            workingDir = repo
        }
        repo.resolve("data/LICENSE").copyTo(dir.resolve("LICENSE"))
        repo.resolve("data/ATTRIBUTION.md").copyTo(dir.resolve("ATTRIBUTION.md"))
        val digest = MessageDigest.getInstance("SHA-256")
        lexicon.inputStream().use { input ->
            val buffer = ByteArray(1 shl 16)
            while (true) {
                val n = input.read(buffer)
                if (n < 0) break
                digest.update(buffer, 0, n)
            }
        }
        dir.resolve("lexicon.sha256").writeText(digest.digest().joinToString("") { "%02x".format(it) } + "\n")
    }
}

val lexicon = tasks.register<Lexicon>("lexicon") {
    description = "Builds the lexicon asset with kunchai-lexgen"
    cargo.set(cargoCommand)
    root.set(repoRoot)
    sources.from(
        repoRoot.resolve("data/sources"),
        repoRoot.resolve("data/LICENSE"),
        repoRoot.resolve("data/ATTRIBUTION.md"),
        repoRoot.resolve("crates/lexgen/src"),
        repoRoot.resolve("crates/lexgen/Cargo.toml"),
        repoRoot.resolve("crates/core/src"),
        repoRoot.resolve("Cargo.lock"),
        repoRoot.resolve("rust-toolchain.toml"),
    )
    outputDir.set(layout.buildDirectory.dir("generated/kunchai/assets"))
}

/** The code's own licence (the repository's LICENSE, MIT), shown by the setup screen. */
abstract class CodeLicence : DefaultTask() {
    @get:InputFile @get:PathSensitive(PathSensitivity.NONE) abstract val licence: RegularFileProperty
    @get:OutputDirectory abstract val outputDir: DirectoryProperty

    @TaskAction
    fun run() {
        val dir = outputDir.get().asFile.resolve("code")
        dir.deleteRecursively()
        dir.mkdirs()
        licence.get().asFile.copyTo(dir.resolve("LICENSE"))
    }
}

val codeLicence = tasks.register<CodeLicence>("codeLicence") {
    description = "Copies the code's licence into the assets"
    licence.set(repoRoot.resolve("LICENSE"))
    outputDir.set(layout.buildDirectory.dir("generated/kunchai/licence"))
}

androidComponents {
    onVariants { variant ->
        variant.sources.assets?.addGeneratedSourceDirectory(lexicon, Lexicon::outputDir)
        variant.sources.assets?.addGeneratedSourceDirectory(codeLicence, CodeLicence::outputDir)
    }
}
