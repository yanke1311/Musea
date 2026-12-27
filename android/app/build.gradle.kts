import java.util.Properties
import javax.inject.Inject
import org.gradle.process.ExecOperations
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.compose.compiler)
}

// ---------- Rust：musea_android（UniFFI）----------
// android/ 的上一级就是 cargo workspace 根。
val rustRoot = rootDir.parentFile

// Desktop and Android ship under one tag. Reserve three digits each for minor and patch.
val museaVersion = Regex("""project\(Musea\s+VERSION\s+(\d+\.\d+\.\d+)\s""")
    .find(rustRoot.resolve("CMakeLists.txt").readText())?.groupValues?.get(1)
    ?: error("Missing Musea project version in CMakeLists.txt")
val museaVersionCode = museaVersion.split('.').map(String::toInt).let { (major, minor, patch) ->
    require(minor < 1000 && patch < 1000)
    (major * 1_000_000L + minor * 1_000 + patch).also { require(it in 1..2_100_000_000L) }.toInt()
}

// 本机相关的配置放 local.properties，不进仓库。例如把 cargo 输出目录挪到别处：
//   musea.cargoTargetDir=E:/Android/CargoTarget/musea-android
// AGP 不会把 local.properties 里的自定义键暴露成 Gradle 属性，所以在这里自己读。
// 不设置时沿用 cargo 的默认行为（含环境变量 CARGO_TARGET_DIR）。
val cargoTargetDirSetting = run {
    val local = rootProject.file("local.properties")
    val value = if (local.exists()) {
        local.inputStream().use { Properties().apply { load(it) } }.getProperty("musea.cargoTargetDir")
    } else {
        null
    }
    value?.takeIf { it.isNotBlank() }
}

/** cargo ndk 交叉编译 musea_android，产物落成 <outputDir>/<abi>/libmusea_android.so，直接当 jniLibs 用。 */
abstract class BuildRustTask @Inject constructor(private val exec: ExecOperations) : DefaultTask() {
    @get:OutputDirectory
    abstract val outputDir: DirectoryProperty

    // 增量判断交给 cargo，这个目录不作为任务输入跟踪。
    @get:Internal
    abstract val workspaceRoot: DirectoryProperty

    @get:Input
    @get:Optional
    abstract val cargoTargetDir: Property<String>

    init {
        // 增量交给 cargo 自己判断，这个任务每次都执行。
        outputs.upToDateWhen { false }
    }

    @TaskAction
    fun build() {
        exec.exec {
            workingDir(workspaceRoot)
            cargoTargetDir.orNull?.let { environment("CARGO_TARGET_DIR", it) }
            commandLine(
                "cargo", "ndk", "-t", "arm64-v8a", "-t", "x86_64",
                "-o", outputDir.get().asFile.absolutePath,
                // core 的 cxx 桥依赖 C++ 运行库；这项让 cargo-ndk 把 libc++_shared.so 一并拷进输出目录。
                "--link-libcxx-shared",
                "build", "-p", "musea_android", "--release", "--locked",
            )
        }
    }
}

/** 从编好的 so 里读 UniFFI 元数据生成 Kotlin。绑定和 so 因此总是成对更新。 */
abstract class GenerateUniffiBindingsTask @Inject constructor(private val exec: ExecOperations) : DefaultTask() {
    @get:InputFile
    abstract val library: RegularFileProperty

    @get:InputFile
    abstract val configFile: RegularFileProperty

    @get:OutputDirectory
    abstract val outputDir: DirectoryProperty

    init {
        outputs.upToDateWhen { false }
    }

    @TaskAction
    fun generate() {
        val target = outputDir.get().asFile
        target.deleteRecursively()
        exec.exec {
            commandLine(
                "uniffi-bindgen", "generate",
                "--library", library.get().asFile.absolutePath,
                "--config", configFile.get().asFile.absolutePath,
                "--language", "kotlin",
                "--out-dir", target.absolutePath,
                // 格式化要靠 ktlint，不要求开发者装它。
                "--no-format",
            )
        }
    }
}

val buildRust = tasks.register<BuildRustTask>("buildRust") {
    workspaceRoot.set(rustRoot)
    cargoTargetDir.set(cargoTargetDirSetting)
    outputDir.set(layout.buildDirectory.dir("rust/jniLibs"))
}

val generateUniffiBindings = tasks.register<GenerateUniffiBindingsTask>("generateUniffiBindings") {
    // 元数据与 ABI 无关，取 x86_64 那份即可。
    library.set(buildRust.flatMap { it.outputDir.file("x86_64/libmusea_android.so") })
    configFile.set(rustRoot.resolve("bindings/android/uniffi.toml"))
    outputDir.set(layout.buildDirectory.dir("generated/uniffi/kotlin"))
}

android {
    namespace = "app.musea.player"
    compileSdk {
        // Compose 1.13（BOM 2026.12.00）要求 compileSdk >= 37.1
        version = release(37) { minorApiLevel = 2 }
    }

    defaultConfig {
        // 体验版与正式版共存，Debug 和 Release 共用同一个体验版包名。
        val preview = providers.gradleProperty("musea.sideBySide").orNull?.let { it.isEmpty() || it.toBoolean() } ?: false
        applicationId = if (preview) "app.musea.player.debug" else "app.musea.player"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        minSdk = 28
        targetSdk = 37
        versionCode = museaVersionCode
        versionName = museaVersion
        manifestPlaceholders["appLabel"] = if (preview) "Musea 体验版" else "@string/app_name"
        ndk {
            abiFilters += listOf("arm64-v8a", "x86_64")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets.getByName("main").assets.srcDir(rustRoot.resolve("third_party/licenses"))

    buildFeatures {
        buildConfig = true
        compose = true
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_17)
    }
}

androidComponents {
    onVariants { variant ->
        variant.sources.jniLibs?.addGeneratedSourceDirectory(buildRust, BuildRustTask::outputDir)
        variant.sources.kotlin?.addGeneratedSourceDirectory(generateUniffiBindings, GenerateUniffiBindingsTask::outputDir)
    }
}

dependencies {
    val composeBom = platform(libs.androidx.compose.bom)
    implementation(composeBom)

    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.compose.animation)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.ui.tooling.preview)
    implementation(libs.androidx.compose.material3)
    androidTestImplementation("androidx.test:runner:1.6.2")
    androidTestImplementation("junit:junit:4.13.2")
    testImplementation("junit:junit:4.13.2")
    // Match rustls-platform-verifier-android in Cargo.lock.
    implementation("org.rustls:rustls-platform-verifier:0.2.0")
    implementation(libs.androidx.media3.exoplayer)
    implementation(libs.androidx.media3.session)
    implementation(libs.androidx.datastore.preferences)
    implementation(libs.kotlinx.coroutines.core)
    implementation(libs.coil.compose)
    implementation(libs.coil.network.okhttp)
    // UniFFI 生成的代码通过 JNA 调 so；Android 上必须用 @aar 变体。
    implementation("net.java.dev.jna:jna:5.19.1@aar")
}
