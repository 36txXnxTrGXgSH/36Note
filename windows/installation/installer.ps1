<#
.SYNOPSIS
    Installe 36Note pour l'utilisateur courant, sans droits d'administrateur (FR-092, D-012).

.DESCRIPTION
    Copie 36note.exe, 36note-mcp.exe et LISEZ-MOI.txt, pris à côté de ce script (archive
    décompressée), dans %LOCALAPPDATA%\Programs\36Note ; crée les raccourcis du menu Démarrer
    « 36Note » et « 36Note Rapide » (et sur le bureau avec -Bureau) ; inscrit 36Note dans
    « Applications installées » pour la désinstallation.

    Une installation précédente est remplacée (mise à jour) de façon atomique : la nouvelle
    version est d'abord préparée dans un dossier voisin (« 36Note.nouveau », fichiers de
    l'utilisateur compris), puis les deux dossiers sont échangés par renommage ; en cas d'échec
    l'ancien dossier est remis en place, et une mise à jour interrompue (coupure) est réparée
    au lancement suivant. Les notes, dans %APPDATA%\36Note, ne sont jamais lues, déplacées ni
    modifiées. Aucun accès réseau.

.PARAMETER Bureau
    Crée aussi les deux raccourcis sur le bureau.

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File .\installer.ps1 -Bureau
#>
[CmdletBinding()]
param(
    [switch]$Bureau,
    # Les paramètres suivants servent aux essais (dossiers temporaires) ; leurs valeurs par
    # défaut sont celles d'une vraie installation.
    [string]$Destination = (Join-Path $env:LOCALAPPDATA 'Programs\36Note'),
    [string]$MenuDemarrer = [Environment]::GetFolderPath('Programs'),
    [string]$DossierBureau = [Environment]::GetFolderPath('Desktop'),
    [string]$CleDesinstallation = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\36Note',
    [switch]$SansInscription,
    # Essais seulement : échoue juste avant l'échange des dossiers (retour arrière vérifié).
    [switch]$EssaiEchecAvantEchange
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'commun.ps1')

try {
    $source = Get-CheminComplet $PSScriptRoot
    $Destination = Get-CheminComplet $Destination
    foreach ($f in @('36note.exe', '36note-mcp.exe')) {
        if (-not (Test-Path -LiteralPath (Join-Path $source $f))) {
            throw "« $f » est introuvable à côté de ce script : décompressez toute l'archive, puis relancez."
        }
    }
    Assert-HorsDesNotes $Destination
    Assert-Ferme $Destination

    $nouveau = "$Destination.nouveau"
    $ancien = "$Destination.ancien"
    # Les deux dossiers voisins sont renommés ou supprimés plus bas : jamais s'ils touchent au
    # dossier des notes (FR-119), vérifié avant le premier renommage.
    Assert-HorsDesNotes $nouveau
    Assert-HorsDesNotes $ancien
    # Mise à jour précédente interrompue entre les deux renommages : l'ancien dossier revient.
    if ((Test-Path -LiteralPath $ancien) -and -not (Test-Path -LiteralPath $Destination)) {
        Rename-Item -LiteralPath $ancien -NewName (Split-Path -Leaf $Destination)
        Write-Warning "Une mise à jour interrompue a été annulée : « $Destination » remis en place."
    }
    foreach ($reste in @($nouveau, $ancien)) {
        if (Test-Path -LiteralPath $reste) { Remove-Item -LiteralPath $reste -Recurse -Force }
    }

    $miseAJour = Test-Path -LiteralPath (Join-Path $Destination $script:Temoin)
    if ($source -eq $Destination) {
        # Relancé depuis le dossier installé : rien à copier.
        Set-Content -LiteralPath (Join-Path $Destination $script:Temoin) -Value 'Installé par installer.ps1 (36Note).' -Encoding UTF8
    }
    else {
        # 1. Préparation complète à côté : copie de l'installation actuelle (fichiers de
        #    l'utilisateur compris), puis les nouveaux fichiers par-dessus.
        if (Test-Path -LiteralPath $Destination) {
            Copy-Item -LiteralPath $Destination -Destination $nouveau -Recurse -Force
        }
        else {
            New-Item -ItemType Directory -Path $nouveau -Force | Out-Null
        }
        foreach ($f in $script:Programmes + $script:Outils) {
            $de = Join-Path $source $f
            if (-not (Test-Path -LiteralPath $de)) {
                Write-Warning "« $f » absent de l'archive : non installé."
                continue
            }
            Copy-Item -LiteralPath $de -Destination (Join-Path $nouveau $f) -Force
        }
        Set-Content -LiteralPath (Join-Path $nouveau $script:Temoin) -Value 'Installé par installer.ps1 (36Note).' -Encoding UTF8
        # 2. Échange par renommage ; retour arrière si le second renommage échoue.
        try {
            if ($EssaiEchecAvantEchange) { throw 'échec simulé avant l''échange (essai)' }
            if (Test-Path -LiteralPath $Destination) {
                Rename-Item -LiteralPath $Destination -NewName (Split-Path -Leaf $ancien)
            }
            Rename-Item -LiteralPath $nouveau -NewName (Split-Path -Leaf $Destination)
        }
        catch {
            if ((Test-Path -LiteralPath $ancien) -and -not (Test-Path -LiteralPath $Destination)) {
                Rename-Item -LiteralPath $ancien -NewName (Split-Path -Leaf $Destination)
            }
            if (Test-Path -LiteralPath $nouveau) { Remove-Item -LiteralPath $nouveau -Recurse -Force }
            throw "mise à jour annulée, l'installation précédente est intacte ($($_.Exception.Message))"
        }
        # 3. L'ancienne version n'est plus utile (contrôle redit juste avant la suppression).
        if (Test-Path -LiteralPath $ancien) {
            Assert-HorsDesNotes $ancien
            Remove-Item -LiteralPath $ancien -Recurse -Force -ErrorAction SilentlyContinue
        }
    }

    $dossiers = @($MenuDemarrer)
    if ($Bureau) { $dossiers += $DossierBureau }
    New-Raccourcis36 $Destination $dossiers

    if (-not $SansInscription) { Set-EntreeDesinstallation $CleDesinstallation $Destination }

    if ($miseAJour) { Write-Host "36Note mis à jour dans « $Destination »." }
    else { Write-Host "36Note installé dans « $Destination »." }
    Write-Host 'Raccourcis « 36Note » et « 36Note Rapide » créés dans le menu Démarrer.'
    Write-Host 'Vos notes (dossier %APPDATA%\36Note) n''ont pas été touchées.'
    exit 0
}
catch {
    Write-Host "Installation impossible : $($_.Exception.Message)" -ForegroundColor Red
    exit 1
}
