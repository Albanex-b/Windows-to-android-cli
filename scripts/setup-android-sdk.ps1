<#
.SYNOPSIS
    Installe dans l'espace utilisateur le strict nécessaire pour que `w2a build` produise une APK :
    cmdline-tools, platform-tools, une plateforme, des build-tools et le NDK.

.DESCRIPTION
    - Aucun droit administrateur, aucune variable d'environnement système modifiée.
    - L'archive cmdline-tools est trouvée dans le dépôt officiel de Google (repository2-3.xml)
      et vérifiée par SHA-1 avant extraction.
    - Les licences du SDK Android doivent être acceptées : sans -AcceptLicenses, sdkmanager
      les affiche et attend une réponse interactive.
    - Supprimer le dossier -SdkRoot désinstalle tout.

.EXAMPLE
    pwsh scripts/setup-android-sdk.ps1 -AcceptLicenses
#>
[CmdletBinding()]
param(
    [string]$SdkRoot = (Join-Path $HOME '.w2a/android-sdk'),
    [string]$Platform = 'android-34',
    [string]$BuildTools = '34.0.0',
    [string]$Ndk = '27.2.12479018',
    [switch]$AcceptLicenses
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'   # Invoke-WebRequest est 10x plus lent avec la barre de progression
$repo = 'https://dl.google.com/android/repository/'

function Step($msg) { Write-Host "[w2a-sdk] $msg" }

New-Item -ItemType Directory -Force -Path $SdkRoot | Out-Null
$sdkmanager = Join-Path $SdkRoot 'cmdline-tools/latest/bin/sdkmanager.bat'

if (-not (Test-Path $sdkmanager)) {
    Step "Lecture du dépôt officiel : ${repo}repository2-3.xml"
    [xml]$xml = (Invoke-WebRequest "${repo}repository2-3.xml" -UseBasicParsing).Content
    $pkg = $xml.'sdk-repository'.remotePackage | Where-Object { $_.path -eq 'cmdline-tools;latest' } | Select-Object -First 1
    if (-not $pkg) { throw "Paquet cmdline-tools;latest introuvable dans le dépôt." }
    $archive = $pkg.archives.archive | Where-Object { $_.'host-os' -eq 'windows' } | Select-Object -First 1
    $url = $repo + $archive.complete.url
    $expected = $archive.complete.checksum
    if ($expected -isnot [string]) { $expected = $expected.'#text' }

    $zip = Join-Path ([IO.Path]::GetTempPath()) $archive.complete.url
    Step "Téléchargement $url"
    Invoke-WebRequest $url -OutFile $zip -UseBasicParsing
    $actual = (Get-FileHash $zip -Algorithm SHA1).Hash.ToLowerInvariant()
    if ($actual -ne $expected.ToLowerInvariant()) {
 Remove-Item $zip -Force
        throw "SHA-1 invalide pour $url (attendu $expected, obtenu $actual)."
    }
    Step "SHA-1 vérifié ($actual)"

    $tmp = Join-Path $SdkRoot '.cmdline-tools-tmp'
    if (Test-Path $tmp) { Remove-Item $tmp -Recurse -Force }
    Expand-Archive $zip -DestinationPath $tmp
    New-Item -ItemType Directory -Force -Path (Join-Path $SdkRoot 'cmdline-tools') | Out-Null
    # L'archive contient un dossier racine « cmdline-tools » : il devient cmdline-tools/latest.
    Move-Item (Join-Path $tmp 'cmdline-tools') (Join-Path $SdkRoot 'cmdline-tools/latest')
    Remove-Item $tmp -Recurse -Force
    Remove-Item $zip -Force
}

if ($AcceptLicenses) {
    Step 'Acceptation des licences du SDK Android (-AcceptLicenses)'
    (1..30 | ForEach-Object { 'y' }) -join "`n" | & $sdkmanager --sdk_root=$SdkRoot --licenses | Out-Null
}

$packages = @('platform-tools', "platforms;$Platform", "build-tools;$BuildTools", "ndk;$Ndk")
Step "Installation : $($packages -join ', ')"
& $sdkmanager --sdk_root=$SdkRoot --install @packages
if ($LASTEXITCODE -ne 0) { throw "sdkmanager a échoué (code $LASTEXITCODE)." }

Step "Terminé. Pour w2a : `$env:ANDROID_HOME = '$SdkRoot'  (w2a cherche aussi ce dossier par défaut)"
