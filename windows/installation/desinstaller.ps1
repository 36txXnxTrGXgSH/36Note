<#
.SYNOPSIS
    Désinstalle 36Note (FR-092, D-012) sans jamais toucher aux notes.

.DESCRIPTION
    Retire les raccourcis « 36Note » et « 36Note Rapide » (menu Démarrer et bureau) qui visent
    l'installation, l'entrée de « Applications installées », puis les seuls fichiers posés par
    installer.ps1 ; le dossier des programmes n'est supprimé que s'il est alors vide.

    Par défaut, le dossier désinstallé est celui de ce script (lancé depuis « Applications
    installées » ou depuis le dossier installé), et seulement s'il porte le témoin posé par
    installer.ps1 : une copie de ce script dans l'archive ne désinstalle rien.

    Les notes, dans le dossier des notes choisi (par défaut %APPDATA%\36Note), sont TOUJOURS
    conservées : ce script ne les lit pas, ne les déplace pas et ne les efface pas. Pour les
    effacer aussi, supprimez ce dossier vous-même, après en avoir gardé une copie si besoin.

.PARAMETER Silencieux
    Ne demande pas d'appuyer sur Entrée à la fin (désinstallation sans fenêtre).
#>
[CmdletBinding()]
param(
    [switch]$Silencieux,
    # Les paramètres suivants servent aux essais (dossiers temporaires) ; leurs valeurs par
    # défaut sont celles d'une vraie installation.
    # Vide : le dossier de ce script (`$PSScriptRoot` n'est pas encore connu ici sous PowerShell 5).
    [string]$Destination = '',
    [string]$MenuDemarrer = [Environment]::GetFolderPath('Programs'),
    [string]$DossierBureau = [Environment]::GetFolderPath('Desktop'),
    [string]$CleDesinstallation = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\36Note',
    [switch]$SansInscription
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'commun.ps1')

function Wait-Entree {
    if (-not $Silencieux) { [void](Read-Host 'Appuyez sur Entrée pour fermer') }
}

$code = 0
try {
    if (-not $Destination) { $Destination = $PSScriptRoot }
    $Destination = Get-CheminComplet $Destination
    if (-not (Test-Path -LiteralPath (Join-Path $Destination $script:Temoin))) {
        throw "« $Destination » n'est pas une installation de 36Note faite par installer.ps1 : rien n'est retiré."
    }
    Assert-HorsDesNotes $Destination
    Assert-Ferme $Destination

    Remove-Raccourcis36 $Destination @($MenuDemarrer, $DossierBureau)
    if (-not $SansInscription -and (Test-Path -LiteralPath $CleDesinstallation)) {
        Remove-Item -LiteralPath $CleDesinstallation -Recurse -Force
    }
    # Ce script en dernier : PowerShell l'a déjà lu en entier.
    foreach ($f in $script:Programmes + @('commun.ps1', $script:Temoin, 'desinstaller.ps1')) {
        $chemin = Join-Path $Destination $f
        if (Test-Path -LiteralPath $chemin) { Remove-Item -LiteralPath $chemin -Force }
    }
    if (@(Get-ChildItem -LiteralPath $Destination -Force).Count -eq 0) {
        Remove-Item -LiteralPath $Destination -Force
    }
    else {
        Write-Host "Des fichiers qui ne viennent pas de l'installation restent dans « $Destination »."
    }
    Write-Host '36Note est désinstallé.'
    Write-Host 'Vos notes sont conservées dans le dossier des notes choisi (par défaut %APPDATA%\36Note) :'
    Write-Host "  $(Get-DossierDesNotesActuel)"
    Write-Host 'Pour les effacer aussi, supprimez ce dossier vous-même.'
}
catch {
    Write-Host "Désinstallation impossible : $($_.Exception.Message)" -ForegroundColor Red
    $code = 1
}
Wait-Entree
exit $code
