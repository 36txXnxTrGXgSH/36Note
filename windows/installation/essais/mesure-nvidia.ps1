<#
.SYNOPSIS
    Mesure de FR-132 : ce que le pilote NVIDIA charge dans 36Note et les processus NVIDIA qui
    démarrent pendant qu'il tourne.

.DESCRIPTION
    Lance l'exécutable donné avec NOTE36_DONNEES sur un dossier temporaire neuf (jamais les
    vraies notes), NOTE36_FERMER_APRES (fermeture seule) et NOTE36_MESURE (temps jusqu'à la
    première image, lu sur la sortie d'erreur). Toutes les 500 ms pendant la durée : modules
    `nv*` chargés par CE processus, et processus NVIDIA (nom `nv*` / `NVIDIA*`, ou chemin sous un
    dossier NVIDIA) apparus depuis le lancement. Observation seulement : aucun processus ni
    réglage NVIDIA n'est arrêté ni modifié. Seul le processus lancé ici est arrêté s'il dépasse
    la durée de 15 s.

    Variables supplémentaires (rendu d'essai) : -Variables @{ NOTE36_ESSAI_RENDU = 'wgpu';
    WGPU_BACKEND = 'dx12' }. Elles ne valent que pour le processus lancé.

.PARAMETER Exe
    Programme à mesurer (36note.exe, ou la sonde de rendu).

.PARAMETER Duree
    Secondes d'observation (30 par défaut).

.PARAMETER Libelle
    Nom de la mesure dans le compte rendu.

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File installation\essais\mesure-nvidia.ps1 -Exe <cible>\debug\36note.exe -Libelle glow
#>
param(
    [Parameter(Mandatory = $true)] [string] $Exe,
    [int] $Duree = 30,
    [string] $Libelle = 'mesure',
    [hashtable] $Variables = @{},
    [string[]] $Arguments = @()
)

$ErrorActionPreference = 'Stop'
$motif = '^(nv|NVIDIA)'

function Get-ProcessusNvidia {
    Get-Process | Where-Object {
        $_.ProcessName -match $motif -or ($_.Path -and $_.Path -match '\\NVIDIA')
    }
}

$donnees = Join-Path ([IO.Path]::GetTempPath()) ("36note-mesure-nvidia-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $donnees | Out-Null
$erreurs = Join-Path $donnees 'stderr.txt'
$sortie = Join-Path $donnees 'stdout.txt'

# Tout ce qui suit dans un try : le dossier temporaire est supprimé même en cas d'erreur.
try {
$avant = @{}
foreach ($p in Get-ProcessusNvidia) { $avant[$p.Id] = $true }

# Variables du seul processus lancé : posées le temps de Start-Process, puis remises.
$poser = @{ NOTE36_DONNEES = $donnees; NOTE36_FERMER_APRES = "$Duree"; NOTE36_MESURE = '1' }
foreach ($k in $Variables.Keys) { $poser[$k] = $Variables[$k] }
$anciennes = @{}
foreach ($k in $poser.Keys) {
    $anciennes[$k] = [Environment]::GetEnvironmentVariable($k, 'Process')
    [Environment]::SetEnvironmentVariable($k, $poser[$k], 'Process')
}
try {
    $debut = Get-Date
    $param = @{ FilePath = $Exe; PassThru = $true; RedirectStandardError = $erreurs; RedirectStandardOutput = $sortie }
    if ($Arguments.Count -gt 0) { $param.ArgumentList = $Arguments }
    $proc = Start-Process @param
    $null = $proc.Handle   # sans cette lecture, ExitCode reste vide après la sortie
} finally {
    foreach ($k in $anciennes.Keys) { [Environment]::SetEnvironmentVariable($k, $anciennes[$k], 'Process') }
}

$modules = @{}
$nouveaux = @{}
$fin = $debut.AddSeconds($Duree + 15)
while (-not $proc.HasExited -and (Get-Date) -lt $fin) {
    try {
        $p = Get-Process -Id $proc.Id -ErrorAction Stop
        foreach ($m in $p.Modules) {
            if ($m.ModuleName -match '^nv') { $modules[$m.ModuleName.ToLower()] = $m.FileName }
        }
    } catch { }
    foreach ($n in Get-ProcessusNvidia) {
        if (-not $avant.ContainsKey($n.Id)) {
            $nouveaux[$n.Id] = [pscustomobject]@{
                Id = $n.Id; Nom = $n.ProcessName; Mo = [int]($n.WorkingSet64 / 1MB)
                Apparu = [int]((Get-Date) - $debut).TotalSeconds
            }
        }
    }
    Start-Sleep -Milliseconds 500
}
if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force }
$proc.WaitForExit()

$journal = Get-Content $erreurs -Encoding UTF8 -ErrorAction SilentlyContinue
$premiere = ($journal | Select-String 'image en (\d+) ms' | Select-Object -First 1)
$ms = if ($premiere) { $premiere.Matches[0].Groups[1].Value } else { '?' }
$adaptateur = ($journal | Select-String 'adaptateur' | Select-Object -First 1)
$vecu = [int]((Get-Date) - $debut).TotalSeconds

"== $Libelle =="
"Programme : $(Split-Path $Exe -Leaf) ($([int]((Get-Item $Exe).Length / 1KB)) Kio), code de sortie $($proc.ExitCode), a tourné $vecu s"
if ($proc.ExitCode -ne 0) { "Sortie d'erreur : " + (($journal | Select-Object -Last 3) -join ' | ') }
"Première image : $ms ms"
if ($adaptateur) { "Adaptateur : $($adaptateur.Line.Trim())" }
"Modules NVIDIA chargés ($($modules.Count)) : " + (($modules.Keys | Sort-Object) -join ', ')
"Injection ShadowPlay/overlay (nvspcap64.dll) : " + $(if ($modules.ContainsKey('nvspcap64.dll')) { 'OUI' } else { 'non' })
$liste = @($nouveaux.Values)
$total = ($liste | Measure-Object -Property Mo -Sum).Sum
"Processus NVIDIA apparus pendant $Duree s : $($liste.Count)" + $(if ($liste.Count) { " ($total Mo)" } else { '' })
foreach ($n in $liste | Sort-Object Apparu) { "  - $($n.Nom) (pid $($n.Id), $($n.Mo) Mo, à $($n.Apparu) s)" }

} finally {
    Remove-Item -Recurse -Force $donnees -ErrorAction SilentlyContinue
}
