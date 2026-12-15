# Installe le runtime CPython officiel pour Android (python.org, « Android embeddable
# package ») utilisé par la méthode runtime Python de w2a.
#
#   pwsh ./scripts/setup-python-android.ps1     # version par défaut
#   pwsh ./scripts/setup-python-android.ps1 -Version 3.14.11
#
# Destination : ~/.w2a/runtimes/python/<version>/{aarch64,x86_64}/prefix
# Les archives sont vérifiées par SHA-256 (sommes publiées sur python.org).
# SPDX-License-Identifier: MIT OR Apache-2.0
param(
    [string]$Version = '3.14.11'
)
$ErrorActionPreference = 'Stop'

# Sommes SHA-256 publiées sur https://www.python.org/downloads/release/python-31411/
$Known = @{
    '3.14.11' = @{
        'aarch64' = '7d4ee7897a964d7045a4f0938d19491583a5e747165d69ad25dfa038189e8ab4'
 'x86_64'  = '01b813a6500a0408a5294883dec293ccd8aff1c8a906e4701aa097176c4b0cd0'
    }
}

$dest = Join-Path $HOME ".w2a/runtimes/python/$Version"
New-Item -ItemType Directory -Force $dest | Out-Null

foreach ($arch in 'aarch64', 'x86_64') {
    $file = "python-$Version-$arch-linux-android.tar.gz"
    $archive = Join-Path $dest $file
    if (-not (Test-Path $archive)) {
 Write-Host "[w2a-python] Téléchargement $file"
        Invoke-WebRequest "https://www.python.org/ftp/python/$Version/$file" -OutFile $archive
    }
    $hash = (Get-FileHash $archive -Algorithm SHA256).Hash.ToLower()
    if ($Known.ContainsKey($Version)) {
        if ($hash -ne $Known[$Version][$arch]) {
     Remove-Item $archive
            throw "SHA-256 inattendu pour $file : $hash (archive supprimée)"
        }
        Write-Host "[w2a-python] $arch : SHA-256 vérifié"
    } else {
 Write-Warning "[w2a-python] Version $Version sans somme connue : comparez $hash avec python.org"
    }

    $out = Join-Path $dest $arch
    if (-not (Test-Path (Join-Path $out 'prefix/lib'))) {
 New-Item -ItemType Directory -Force $out | Out-Null
        # Sous Windows, tar échoue sur les liens symboliques de l'archive (libsqlite3.so.0,
 # *.pc) : ils ne servent pas à w2a, on ignore ces erreurs et on vérifie après.
        tar -xzf $archive -C $out 2>$null
    }
    $lib = Get-ChildItem (Join-Path $out 'prefix/lib') -Filter 'libpython3.*.so' -ErrorAction SilentlyContinue
    if (-not $lib) { throw "Extraction incomplète : libpython introuvable dans $out" }
}
Write-Host "[w2a-python] Terminé : $dest"
