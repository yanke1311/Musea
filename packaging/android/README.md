# Android release

The [release workflow](../../.github/workflows/release.yml) produces one APK for arm64-v8a and x86_64 (Android 9 or newer). The app reads the version from the root CMake project. The version code is `major × 1,000,000 + minor × 1,000 + patch`, with minor and patch below 1000.

## Signing

Configure these GitHub Actions secrets before pushing a release tag. Keep a secure backup of the original signing key. Android upgrades require the same signing identity.

| Secret | Value |
| --- | --- |
| `ANDROID_KEYSTORE_BASE64` | Base64 of the binary release keystore, encoded as a single line |
| `ANDROID_KEY_ALIAS` | Signing key alias |
| `ANDROID_STORE_PASSWORD` | Keystore password |
| `ANDROID_KEY_PASSWORD` | Private key password, same as the store password when required by PKCS12 |

A manual run builds and checks the unsigned release APK and uploads the debug APK for testing. It does not access the signing secrets or publish a release. A pushed stable version tag matching the project version additionally signs and verifies `Musea-<version>-android.apk`. A missing secret or failed check blocks publication of the entire release.

## Local verification

Install JDK 21, Android SDK platform 37.2, build tools 36.0.0, NDK 28.2.13676358 and Rust 1.94.1. Set `ANDROID_HOME` to the SDK and `ANDROID_NDK_HOME` to the NDK directory. From the repository root run

```sh
rustup target add aarch64-linux-android x86_64-linux-android
cargo install cargo-ndk --version 4.1.2 --locked
cargo install uniffi --version 0.33.0 --locked --features cli --bin uniffi-bindgen
(cd android && bash gradlew :app:test :app:lint :app:assembleDebug :app:assembleRelease :app:assembleDebugAndroidTest)
export PATH="$ANDROID_HOME/build-tools/36.0.0:$PATH"
bash packaging/android/verify.sh android/app/build/outputs/apk/release/app-release-unsigned.apk
```

Run `bash gradlew :app:connectedDebugAndroidTest` from `android/` only with a disposable emulator connected. Gradle may uninstall the app and remove its local data when the test ends.
