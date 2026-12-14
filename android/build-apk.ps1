# RustCraft для Android
# Собирает .so и упаковывает в APK.

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
$Sdk = "$env:LOCALAPPDATA\dsh-android\sdk"
$Ndk = "$Sdk\ndk\android-ndk-r27c"
$Jdk = "$env:LOCALAPPDATA\dsh-android\jdk-17.0.21.1+2"
$MinGW = "$env:LOCALAPPDATA\dsh-android\mingw\mingw64\bin"
$BuildTools = "$Sdk\build-tools\34.0.0"
$Platform = "$Sdk\platforms\android-34"

$env:JAVA_HOME = $Jdk
$env:Path = "$Jdk\bin;$MinGW;$env:USERPROFILE\.cargo\bin;$env:Path"

# NDK-линкер для aarch64
$Api = 24
$Toolchain = "$Ndk\toolchains\llvm\prebuilt\windows-x86_64\bin"
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = "$Toolchain\aarch64-linux-android$Api-clang.cmd"

$Abi = if ($args.Count -gt 0) { $args[0] } else { "arm64-v8a" }
$Target = "aarch64-linux-android"

Write-Host "== Сборка Rust ($Target) =="
Push-Location $Root
$RepoRoot = Split-Path -Parent $Root
& cargo build --release -p rustcraft-android --target $Target
Pop-Location

$So = "$RepoRoot\target\$Target\release\librustcraft_android.so"
if (!(Test-Path $So)) { throw "Не найден $So" }

$Out = "$Root\build"
$ApkDir = "$Out\apk"
if (Test-Path $ApkDir) { Remove-Item -Recurse -Force $ApkDir }
New-Item -ItemType Directory -Force -Path "$ApkDir\lib\$Abi" | Out-Null
Copy-Item $So "$ApkDir\lib\$Abi\librustcraft_android.so"

Write-Host "== Манифест =="
$Manifest = @'
<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="com.rustcraft.game"
    android:versionCode="1"
    android:versionName="1.0">
    <uses-feature android:glEsVersion="0x00020000" android:required="true" />
    <uses-feature android:name="android.hardware.touchscreen" android:required="true" />
    <uses-permission android:name="android.permission.WRITE_EXTERNAL_STORAGE" android:maxSdkVersion="28" />
    <application
        android:label="RustCraft"
        android:hasCode="false"
        android:screenOrientation="sensorLandscape"
        android:allowBackup="true">
        <activity
            android:name="android.app.NativeActivity"
            android:exported="true"
            android:screenOrientation="sensorLandscape"
            android:configChanges="orientation|keyboardHidden|screenSize">
            <meta-data android:name="android.app.lib_name" android:value="rustcraft_android" />
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>
    </application>
</manifest>
'@
Set-Content -Path "$Out\AndroidManifest.xml" -Value $Manifest -Encoding UTF8 -NoNewline

Write-Host "== Упаковка =="
$Base = "$Out\base.apk"
if (Test-Path $Base) { Remove-Item -Force $Base }

& "$BuildTools\aapt2.exe" link -o $Base -I "$Platform\android.jar" --min-sdk-version 24 --target-sdk-version 34 --version-code 1 --version-name 1.0 $Out\AndroidManifest.xml
& "$BuildTools\aapt2.exe" link -o $Base -I "$Platform\android.jar" --min-sdk-version 24 --target-sdk-version 34 --version-code 1 --version-name 1.0 "C:\Users\VIP KAZAX\AppData\Local\dsh-android\sdk\build-tools\34.0.0"
Write-Host "OK: $Base"
