# Fonctions communes à installer.ps1, desinstaller.ps1 et creer-raccourcis.ps1 (FR-092, D-012).
# Aucune de ces fonctions n'écrit dans le dossier des notes ; elles ne lisent que le repère du
# dossier choisi (%APPDATA%\36Note\emplacement.json, D-051), pour ne jamais y toucher. Elles ne
# connaissent sinon que le dossier des programmes, les raccourcis et l'entrée de désinstallation.
# Aucun accès réseau.

Set-StrictMode -Version 2.0

# Fichiers posés dans le dossier des programmes, et eux seuls retirés à la désinstallation.
$script:Programmes = @('36note.exe', '36note-mcp.exe', 'LISEZ-MOI.txt')
$script:Outils = @('desinstaller.ps1', 'commun.ps1')
# Témoin d'une installation faite par installer.ps1 : desinstaller.ps1 refuse un dossier sans lui.
$script:Temoin = '.36note-installation'
$script:Raccourcis = @(
    @{ Nom = '36Note.lnk'; Arguments = ''; Icone = 0; Description = '36Note : notes chiffrées' },
    @{ Nom = '36Note Rapide.lnk'; Arguments = '--rapide'; Icone = 1; Description = '36Note : notes rapides' }
)

function Get-CheminComplet([string]$Chemin) {
    return [System.IO.Path]::GetFullPath($Chemin).TrimEnd('\')
}

# Vrai si `Chemin` est `Dossier` ou se trouve dedans (sans tenir compte de la casse).
function Test-Dedans([string]$Chemin, [string]$Dossier) {
    $c = (Get-CheminComplet $Chemin) + '\'
    $d = (Get-CheminComplet $Dossier) + '\'
    return $c.StartsWith($d, [System.StringComparison]::OrdinalIgnoreCase)
}

# Dossier des notes choisi dans 36Note (Fichier > Dossier des notes, D-051), lu dans le repère
# %APPDATA%\36Note\emplacement.json ; $null s'il n'y en a pas ou s'il est illisible.
function Get-DossierChoisi {
    if (-not $env:APPDATA) { return $null }
    $repere = Join-Path $env:APPDATA '36Note\emplacement.json'
    if (-not (Test-Path -LiteralPath $repere)) { return $null }
    try { $dossier = (Get-Content -LiteralPath $repere -Raw -Encoding UTF8 | ConvertFrom-Json).dossier }
    catch { return $null }
    if ($dossier) { return [string]$dossier }
    return $null
}

# Dossiers des notes de l'utilisateur, à ne jamais toucher.
function Get-DossiersDesNotes {
    $dossiers = @()
    if ($env:APPDATA) { $dossiers += (Join-Path $env:APPDATA '36Note') }
    if ($env:NOTE36_DONNEES) { $dossiers += $env:NOTE36_DONNEES }
    $choisi = Get-DossierChoisi
    if ($choisi) { $dossiers += $choisi }
    return $dossiers
}

# Le dossier des notes en service : NOTE36_DONNEES, sinon le dossier choisi, sinon %APPDATA%\36Note.
function Get-DossierDesNotesActuel {
    if ($env:NOTE36_DONNEES) { return $env:NOTE36_DONNEES }
    $choisi = Get-DossierChoisi
    if ($choisi) { return $choisi }
    if ($env:APPDATA) { return (Join-Path $env:APPDATA '36Note') }
    return '%APPDATA%\36Note'
}

# Refuse un dossier des programmes qui contient le dossier des notes ou s'y trouve.
function Assert-HorsDesNotes([string]$Destination) {
    foreach ($notes in Get-DossiersDesNotes) {
        if ((Test-Dedans $Destination $notes) -or (Test-Dedans $notes $Destination)) {
            throw "Le dossier « $Destination » touche au dossier des notes « $notes » : refusé."
        }
    }
}

# 36note.exe ou 36note-mcp.exe lancés depuis `Dossier`.
function Get-ProcessusOuverts([string]$Dossier) {
    $ouverts = @()
    foreach ($p in @(Get-Process -Name '36note', '36note-mcp' -ErrorAction SilentlyContinue)) {
        $chemin = $null
        try { $chemin = $p.Path } catch { $chemin = $null }
        if ($chemin -and (Test-Dedans $chemin $Dossier)) { $ouverts += $p }
    }
    return $ouverts
}

function Assert-Ferme([string]$Dossier) {
    if (@(Get-ProcessusOuverts $Dossier).Count -gt 0) {
        throw "36Note est ouvert (ou un client IA utilise 36note-mcp) : fermez-le, puis relancez."
    }
}

# Crée (ou remplace) un raccourci vers `Cible` ; l'icône est celle de `Cible` à l'index donné
# (0 : 36Note, 1 : 36Note Rapide, ressources de build.rs).
function New-Raccourci36([string]$Chemin, [string]$Cible, [string]$Arguments, [int]$Icone, [string]$Description) {
    $dossier = Split-Path -Parent $Chemin
    if (-not (Test-Path -LiteralPath $dossier)) { New-Item -ItemType Directory -Path $dossier -Force | Out-Null }
    $shell = New-Object -ComObject WScript.Shell
    $lien = $shell.CreateShortcut($Chemin)
    $lien.TargetPath = $Cible
    $lien.Arguments = $Arguments
    $lien.WorkingDirectory = Split-Path -Parent $Cible
    $lien.IconLocation = "$Cible,$Icone"
    $lien.Description = $Description
    $lien.Save()
}

# Cible d'un raccourci existant, ou $null.
function Get-CibleRaccourci([string]$Chemin) {
    if (-not (Test-Path -LiteralPath $Chemin)) { return $null }
    $shell = New-Object -ComObject WScript.Shell
    return $shell.CreateShortcut($Chemin).TargetPath
}

# Les deux raccourcis dans chacun de `Dossiers`, vers `Dossier\36note.exe`.
function New-Raccourcis36([string]$Programmes, [string[]]$Dossiers) {
    $cible = Join-Path $Programmes '36note.exe'
    foreach ($dossier in $Dossiers) {
        foreach ($r in $script:Raccourcis) {
            New-Raccourci36 (Join-Path $dossier $r.Nom) $cible $r.Arguments $r.Icone $r.Description
        }
    }
}

# Retire les deux raccourcis de chacun de `Dossiers`, seulement s'ils visent `Programmes` (un
# raccourci du même nom vers une autre copie de 36Note est laissé).
function Remove-Raccourcis36([string]$Programmes, [string[]]$Dossiers) {
    foreach ($dossier in $Dossiers) {
        foreach ($r in $script:Raccourcis) {
            $chemin = Join-Path $dossier $r.Nom
            $cible = Get-CibleRaccourci $chemin
            if ($cible -and (Test-Dedans $cible $Programmes)) {
                Remove-Item -LiteralPath $chemin -Force
            }
        }
    }
}

# Valeurs de l'entrée « Applications installées » (clé Uninstall de HKCU).
function Get-EntreeDesinstallation([string]$Destination) {
    $exe = Join-Path $Destination '36note.exe'
    $version = $null
    if (Test-Path -LiteralPath $exe) { $version = (Get-Item -LiteralPath $exe).VersionInfo.ProductVersion }
    if (-not $version) { $version = 'inconnue' }
    $taille = 0
    foreach ($f in $script:Programmes) {
        $chemin = Join-Path $Destination $f
        if (Test-Path -LiteralPath $chemin) { $taille += (Get-Item -LiteralPath $chemin).Length }
    }
    $desinstaller = Join-Path $Destination 'desinstaller.ps1'
    $commande = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$desinstaller`""
    return [ordered]@{
        DisplayName          = '36Note'
        DisplayVersion       = $version
        Publisher            = '36Note'
        InstallLocation      = $Destination
        DisplayIcon          = "$exe,0"
        UninstallString      = $commande
        QuietUninstallString = "$commande -Silencieux"
        NoModify             = 1
        NoRepair             = 1
        EstimatedSize        = [int][Math]::Ceiling($taille / 1KB)
    }
}

function Set-EntreeDesinstallation([string]$Cle, [string]$Destination) {
    $entree = Get-EntreeDesinstallation $Destination
    New-Item -Path $Cle -Force | Out-Null
    foreach ($nom in $entree.Keys) {
        $valeur = $entree[$nom]
        $type = if ($valeur -is [int]) { 'DWord' } else { 'String' }
        New-ItemProperty -Path $Cle -Name $nom -Value $valeur -PropertyType $type -Force | Out-Null
    }
}
