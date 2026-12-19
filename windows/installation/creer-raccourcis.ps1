<#
.SYNOPSIS
    Version portable (FR-092) : crée les raccourcis « 36Note » et « 36Note Rapide » vers le
    36note.exe de ce dossier, sans rien copier ni inscrire.

.DESCRIPTION
    Pour garder 36Note dans le dossier où l'archive a été décompressée. Les raccourcis vont dans
    le menu Démarrer (et sur le bureau avec -Bureau). -Retirer les enlève (seulement ceux qui
    visent ce dossier). Les notes, dans %APPDATA%\36Note, ne sont jamais touchées. Aucun accès
    réseau.

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File .\creer-raccourcis.ps1 -Bureau
#>
[CmdletBinding()]
param(
    [switch]$Bureau,
    [switch]$Retirer,
    [string]$MenuDemarrer = [Environment]::GetFolderPath('Programs'),
    [string]$DossierBureau = [Environment]::GetFolderPath('Desktop')
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'commun.ps1')

try {
    $ici = Get-CheminComplet $PSScriptRoot
    if ($Retirer) {
        Remove-Raccourcis36 $ici @($MenuDemarrer, $DossierBureau)
        Write-Host 'Raccourcis de 36Note retirés.'
        exit 0
    }
    if (-not (Test-Path -LiteralPath (Join-Path $ici '36note.exe'))) {
        throw '« 36note.exe » est introuvable à côté de ce script.'
    }
    $dossiers = @($MenuDemarrer)
    if ($Bureau) { $dossiers += $DossierBureau }
    New-Raccourcis36 $ici $dossiers
    Write-Host "Raccourcis « 36Note » et « 36Note Rapide » créés vers « $ici »."
    Write-Host 'Si vous déplacez ce dossier, relancez ce script.'
    exit 0
}
catch {
    Write-Host "Raccourcis non créés : $($_.Exception.Message)" -ForegroundColor Red
    exit 1
}
