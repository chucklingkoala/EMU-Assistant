plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "com.chucklingkoala.emuassistant.usb"
    compileSdk = 35
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    defaultConfig { minSdk = 29 }
    sourceSets["main"].jniLibs.srcDir(layout.buildDirectory.dir("native"))
}

val buildReader by tasks.registering(Exec::class) {
    val windows = System.getProperty("os.name").startsWith("Windows")
    val host = if (windows) "windows-x86_64" else "linux-x86_64"
    val ndk = System.getenv("ANDROID_NDK_HOME") ?: rootProject.file(".gradle/sdk/android-ndk-r27c").path
    val clang = "aarch64-linux-android29-clang" + if (windows) ".cmd" else ""
    environment("CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER", "$ndk/toolchains/llvm/prebuilt/$host/bin/$clang")
    workingDir(rootProject.file("ntfs"))
    commandLine("cargo", "build", "--locked", "--release", "--target", "aarch64-linux-android")
    if (gradle.startParameter.isOffline) environment("CARGO_NET_OFFLINE", "true")
}

val stageReader by tasks.registering(Copy::class) {
    dependsOn(buildReader)
    from(rootProject.file("ntfs/target/aarch64-linux-android/release/libemu_ntfs.so"))
    into(layout.buildDirectory.dir("native/arm64-v8a"))
}

tasks.named("preBuild") { dependsOn(stageReader) }

dependencies {
    testImplementation("junit:junit:4.13.2")
}
