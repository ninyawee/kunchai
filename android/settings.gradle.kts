// The Android shell of kunchai: a Kotlin input method over the Rust core, reached through the
// C ABI of crates/ffi. See docs/spec.md, "Android shell".
pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
    }
}
rootProject.name = "kunchai"
include(":app")
