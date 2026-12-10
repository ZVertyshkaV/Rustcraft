# Сборка APK RustCraft (arm64 + x86_64) и установка на устройство.
$ErrorActionPreference = "Continue"
$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
$Project = Split-Path -Parent $Root
$Sdk = "$env:LOCALAPPDATA\dsh-android\sdk"
$Jdk = "$env:LOCALAPPDATA\dsh-android\jdk-17.0.21.1+2"
$Ndk = "$Sdk\ndk\android-ndk-r27c"
$Bt = "$Sdk\build-tools\34.0.0"
$Platform = "$Sdk\platforms\android-34"
$MinGW = "$env:LOCALAPPDATA\dsh-android\mingw\mingw64\bin"
$Tc = "$Ndk\toolchains\llvm\prebuilt\windows-x86_64\bin"

$env:JAVA_HOME = $Jdk
$env:Path = "$Jdk\bin;$MinGW;$env:USERPROFILE\.cargo\bin;$env:Path"
$Toolchain = "stable-x86_64-pc-windows-gnu"
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = "$Tc\aarch64-linux-android24-clang.cmd"
$env:CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER = "$Tc\x86_64-linux-android24-clang.cmd"

Push-Location $Project

Write-Host "== Сборка arm64-v8a =="
& cargo "+$Toolchain" build --release -p rustcraft-android --target aarch64-linux-android
Write-Host "== Сборка x86_64 =="
& cargo "+$Toolchain" build --release -p rustcraft-android --target x86_64-linux-android

$Out = "$Project\build"
$Stage = "$Out\stage"
if (Test-Path $Stage) { Remove-Item -Recurse -Force $Stage }
New-Item -ItemType Directory -Force -Path "$Stage\lib\arm64-v8a", "$Stage\lib\x86_64" | Out-Null
Copy-Item "$Project\target\aarch64-linux-android\release\librustcraft_android.so" "$Stage\lib\arm64-v8a\"
Copy-Item "$Project\target\x86_64-linux-android\release\librustcraft_android.so" "$Stage\lib\x86_64\"

# Манифест
$Manifest = @'
<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="com.rustcraft.game" android:versionCode="1" android:versionName="1.0">
    <uses-feature android:glEsVersion="0x00020000" android:required="true" />
    <application android:label="RustCraft" android:hasCode="true" android:allowBackup="false">
        <activity android:name="com.rustcraft.game.MainActivity" android:exported="true"
            android:screenOrientation="sensorLandscape"
            android:configChanges="orientation|keyboardHidden|screenSize|screenLayout|uiMode">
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

# Java-активность -> dex
Write-Host "== Java -> dex =="
if (Test-Path "$Out\classes") { Remove-Item -Recurse -Force "$Out\classes" }
& "$Jdk\bin\javac.exe" -source 8 -target 8 -bootclasspath "$Platform\android.jar" -d "$Out\classes" "$Root\java\com\rustcraft\game\MainActivity.java" 2>$null
& "$Bt\d8.bat" --lib "$Platform\android.jar" --min-api 24 --output "$Out" "$Out\classes\com\rustcraft\game\MainActivity.class" 2>$null

Write-Host "== Упаковка =="
$Base = "$Out\base.apk"
if (Test-Path $Base) { Remove-Item -Force $Base }
& "$Bt\aapt2.exe" link -o $Base -I "$Platform\android.jar" --manifest "$Out\AndroidManifest.xml" --min-sdk-version 24 --target-sdk-version 34 --version-code 1 --version-name 1.0

Push-Location $Stage
& "$Jdk\bin\jar.exe" uf $Base "lib"
Pop-Location
& "$Jdk\bin\jar.exe" uf $Base -C $Out "classes.dex"

$Aligned = "$Out\app-aligned.apk"
& "$Bt\zipalign.exe" -f -p 4 $Base $Aligned

$Ks = "$Out\rustcraft.keystore"
if (!(Test-Path $Ks)) {
    & "$Jdk\bin\keytool.exe" -genkeypair -keystore $Ks -alias rustcraft -storepass rustcraft -keypass rustcraft -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=RustCraft,O=RustCraft,C=RU" 2>$null
}
$Apk = "$Out\RustCraft.apk"
if (Test-Path $Apk) { Remove-Item -Force $Apk }
& "$Bt\apksigner.bat" sign --ks $Ks --ks-pass pass:rustcraft --key-pass pass:rustcraft --out $Apk $Aligned

Pop-Location
Write-Host "ГОТОВО: $Apk"

