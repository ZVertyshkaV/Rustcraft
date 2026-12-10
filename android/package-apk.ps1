# Собирает APK из собранной .so (без Gradle).
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
$Project = Split-Path -Parent $Root
$Sdk = "$env:LOCALAPPDATA\dsh-android\sdk"
$Jdk = "$env:LOCALAPPDATA\dsh-android\jdk-17.0.21.1+2"
$BuildTools = "$Sdk\build-tools\34.0.0"
$Platform = "$Sdk\platforms\android-34"

$env:JAVA_HOME = $Jdk
$env:Path = "$Jdk\bin;$env:Path"

$So = "$Project\target\aarch64-linux-android\release\librustcraft_android.so"
if (!(Test-Path $So)) { throw "Сначала соберите .so" }

$Out = "$Project\build"
if (Test-Path "$Out\stage") { Remove-Item -Recurse -Force "$Out\stage" }
New-Item -ItemType Directory -Force -Path "$Out\stage\lib\arm64-v8a" | Out-Null
Copy-Item $So "$Out\stage\lib\arm64-v8a\librustcraft_android.so"

# Манифест (используем пользовательский подкласс активности)
$Manifest = @'
<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="com.rustcraft.game"
    android:versionCode="1"
    android:versionName="1.0">
    <uses-feature android:glEsVersion="0x00020000" android:required="true" />
    <application
        android:label="RustCraft"
        android:hasCode="true"
        android:allowBackup="true">
        <activity
            android:name="com.rustcraft.game.MainActivity"
            android:exported="true"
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

Write-Host "== Компиляция ресурсов и манифеста =="
$Flat = "$Out\flat.zip"
& "$BuildTools\aapt2.exe" compile --dir "$Root\res" -o "$Flat" 2>$null
if (!(Test-Path $Flat)) { New-Item -ItemType File -Path $Flat | Out-Null; $FlatArgs = @() } else { $FlatArgs = @("-R", $Flat) }

$Base = "$Out\base.apk"
if (Test-Path $Base) { Remove-Item -Force $Base }
$aapt2 = @("link", "-o", $Base, "-I", "$Platform\android.jar", "--manifest", "$Out\AndroidManifest.xml",
    "--min-sdk-version", "24", "--target-sdk-version", "34", "--version-code", "1", "--version-name", "1.0")
if ($FlatArgs.Count -gt 0) { $aapt2 += $FlatArgs }
& "$BuildTools\aapt2.exe" @aapt2
if (!(Test-Path $Base)) { throw "aapt2 link не создал APK" }

Write-Host "== Добавление .so и dex =="
Push-Location "$Out\stage"
& "$Jdk\bin\jar.exe" uf $Base "lib"
Pop-Location

$Dex = "$Root\dex\classes.dex"
if (Test-Path $Dex) {
    & "$Jdk\bin\jar.exe" uf $Base -C "$Root\dex" classes.dex
}

Write-Host "== Выравнивание и подпись =="
$Aligned = "$Out\app-aligned.apk"
& "$BuildTools\zipalign.exe" -f -p 4 $Base $Aligned

$KeyStore = "$Project\build\rustcraft.keystore"
$Apk = "$Project\build\RustCraft.apk"
if (!(Test-Path $KeyStore)) {
    & "$Jdk\bin\keytool.exe" -genkeypair -keystore $KeyStore -alias rustcraft -storepass rustcraft -keypass rustcraft -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=RustCraft,O=RustCraft,C=RU" 2>$null
}
if (Test-Path $Apk) { Remove-Item -Force $Apk }
& "$BuildTools\apksigner.bat" sign --ks $KeyStore --ks-pass pass:rustcraft --key-pass pass:rustcraft --out $Apk $Aligned
if (!(Test-Path $Apk)) { throw "Подпись не удалась" }
Write-Host "ГОТОВО: $Apk"
