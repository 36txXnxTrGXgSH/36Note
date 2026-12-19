<#
.SYNOPSIS
    Essais des scripts d'installation (FR-092), entièrement dans un dossier temporaire.

.DESCRIPTION
    Installe, met à jour et désinstalle 36Note dans un dossier temporaire, avec des raccourcis
    dans des dossiers temporaires et sans inscription dans le registre (-SansInscription) :
    rien n'est installé sur ce poste. %APPDATA% est redirigé vers un faux dossier de notes
    (données inventées) dont on vérifie qu'il n'est jamais touché. Les programmes sont des
    copies de PING.EXE de Windows (un vrai exécutable, pour l'essai « 36Note ouvert »).

    Code de sortie 0 si tout passe, 1 sinon.

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File installation\essais\essais-installation.ps1
#>
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

$scripts = Split-Path -Parent $PSScriptRoot
$racine = Join-Path ([System.IO.Path]::GetTempPath()) ("36note-essais-installation-" + [guid]::NewGuid().ToString('N'))
$echecs = New-Object System.Collections.Generic.List[string]
$reussis = 0

function Test-Que([bool]$Condition, [string]$Libelle) {
    if ($Condition) { $script:reussis++ } else { $script:echecs.Add($Libelle); Write-Host "ÉCHEC : $Libelle" -ForegroundColor Red }
}

# Lance un script dans un PowerShell à part (comme le ferait l'utilisateur) ; rend le code de sortie.
function Invoke-Script([string]$Script, [string[]]$Arguments) {
    $tous = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $Script) + $Arguments
    $sortie = & powershell.exe @tous 2>&1
    $code = $LASTEXITCODE
    $sortie | ForEach-Object { Write-Verbose "  | $_" }
    return @{ Code = $code; Texte = ($sortie | Out-String) }
}

function Get-Lien([string]$Chemin) {
    $shell = New-Object -ComObject WScript.Shell
    return $shell.CreateShortcut($Chemin)
}

function Get-Empreinte([string]$Dossier) {
    $lignes = Get-ChildItem -LiteralPath $Dossier -Recurse -Force -File |
        Sort-Object FullName |
        ForEach-Object { $_.FullName.Substring($Dossier.Length) + ' ' + (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash }
    return ($lignes -join "`n")
}

$appdataAvant = $env:APPDATA
$donneesAvant = $env:NOTE36_DONNEES
try {
    # --- Préparation : archive factice, faux profil.
    $archive = Join-Path $racine 'archive'
    $archive2 = Join-Path $racine 'archive-2'
    $profil = Join-Path $racine 'profil'
    $installe = Join-Path $profil 'LocalAppData\Programs\36Note'
    $menu = Join-Path $profil 'Menu Démarrer'
    $bureau = Join-Path $profil 'Bureau'
    $appdata = Join-Path $profil 'AppData'
    $notes = Join-Path $appdata '36Note'
    foreach ($d in @($archive, $archive2, $menu, $bureau, $notes)) { New-Item -ItemType Directory -Path $d -Force | Out-Null }
    $ping = Join-Path $env:SystemRoot 'System32\PING.EXE'
    foreach ($a in @($archive, $archive2)) {
        foreach ($f in @('installer.ps1', 'desinstaller.ps1', 'commun.ps1', 'creer-raccourcis.ps1', 'LISEZ-MOI.txt')) {
            Copy-Item -LiteralPath (Join-Path $scripts $f) -Destination $a
        }
        Copy-Item -LiteralPath $ping -Destination (Join-Path $a '36note.exe')
        Copy-Item -LiteralPath $ping -Destination (Join-Path $a '36note-mcp.exe')
    }
    # Version 2 : un programme différent (un octet ajouté) pour la mise à jour.
    [System.IO.File]::AppendAllText((Join-Path $archive2 '36note-mcp.exe'), 'v2')
    Set-Content -LiteralPath (Join-Path $notes '36note.json') -Value '{"items":[{"id":"note-inventee","title":"Essai"}]}' -Encoding UTF8
    New-Item -ItemType Directory -Path (Join-Path $notes 'images') -Force | Out-Null
    Set-Content -LiteralPath (Join-Path $notes 'images\image-inventee.img') -Value 'chiffre-invente' -Encoding UTF8
    $empreinteNotes = Get-Empreinte $notes
    $env:APPDATA = $appdata
    $env:NOTE36_DONNEES = $null
    $communs = @('-Destination', $installe, '-MenuDemarrer', $menu, '-DossierBureau', $bureau)

    # --- Aucun accès réseau dans les scripts.
    foreach ($f in @('installer.ps1', 'desinstaller.ps1', 'commun.ps1', 'creer-raccourcis.ps1', 'installer.bat')) {
        $texte = Get-Content -LiteralPath (Join-Path $scripts $f) -Raw
        Test-Que (-not ($texte -match '(?i)https?://|Invoke-WebRequest|Invoke-RestMethod|WebClient|Start-BitsTransfer|curl|wget')) "$f sans accès réseau"
    }

    # --- Installation.
    $r = Invoke-Script (Join-Path $archive 'installer.ps1') ($communs + @('-Bureau', '-SansInscription'))
    Test-Que ($r.Code -eq 0) "installation : code 0 ($($r.Texte))"
    foreach ($f in @('36note.exe', '36note-mcp.exe', 'LISEZ-MOI.txt', 'desinstaller.ps1', 'commun.ps1', '.36note-installation')) {
        Test-Que (Test-Path -LiteralPath (Join-Path $installe $f)) "installé : $f"
    }
    Test-Que (-not (Test-Path -LiteralPath (Join-Path $installe 'installer.ps1'))) "installer.ps1 non copié"
    $exe = Join-Path $installe '36note.exe'
    foreach ($dossier in @($menu, $bureau)) {
        $l1 = Get-Lien (Join-Path $dossier '36Note.lnk')
        $l2 = Get-Lien (Join-Path $dossier '36Note Rapide.lnk')
        Test-Que (Test-Path -LiteralPath (Join-Path $dossier '36Note.lnk')) "raccourci 36Note dans $dossier"
        Test-Que ($l1.TargetPath -eq $exe -and $l1.Arguments -eq '' -and $l1.IconLocation -eq "$exe,0") "raccourci 36Note : cible, icône 0 ($($l1.TargetPath) $($l1.IconLocation))"
        Test-Que ($l2.TargetPath -eq $exe -and $l2.Arguments -eq '--rapide' -and $l2.IconLocation -eq "$exe,1") "raccourci 36Note Rapide : --rapide, icône 1 ($($l2.Arguments) $($l2.IconLocation))"
        Test-Que ($l1.WorkingDirectory -eq $installe) "raccourci : dossier de travail"
    }
    Test-Que ((Get-Empreinte $notes) -eq $empreinteNotes) "notes intactes après installation"

    # --- Entrée « Applications installées » (valeurs, sans écrire dans le registre).
    . (Join-Path $scripts 'commun.ps1')
    $entree = Get-EntreeDesinstallation $installe
    Test-Que ($entree.DisplayName -eq '36Note') "entrée : DisplayName"
    Test-Que ($entree.InstallLocation -eq $installe) "entrée : InstallLocation"
    Test-Que ($entree.DisplayIcon -eq "$exe,0") "entrée : DisplayIcon"
    Test-Que ($entree.UninstallString -like "*-File `"$installe\desinstaller.ps1`"") "entrée : UninstallString ($($entree.UninstallString))"
    Test-Que ($entree.QuietUninstallString -like '*-Silencieux') "entrée : QuietUninstallString"
    Test-Que ($entree.NoModify -eq 1 -and $entree.NoRepair -eq 1 -and $entree.EstimatedSize -gt 0) "entrée : NoModify, NoRepair, EstimatedSize"
    Test-Que ($entree.DisplayVersion -ne '') "entrée : DisplayVersion ($($entree.DisplayVersion))"

    # --- 36Note ouvert : mise à jour refusée, rien de changé.
    $ouvert = Start-Process -FilePath $exe -ArgumentList '-n', '30', '127.0.0.1' -WindowStyle Hidden -PassThru
    try {
        Start-Sleep -Milliseconds 500
        $r = Invoke-Script (Join-Path $archive2 'installer.ps1') ($communs + @('-SansInscription'))
        Test-Que ($r.Code -eq 1 -and $r.Texte -match 'ouvert') "36Note ouvert : mise à jour refusée ($($r.Texte))"
        $r = Invoke-Script (Join-Path $installe 'desinstaller.ps1') ($communs + @('-SansInscription', '-Silencieux'))
        Test-Que ($r.Code -eq 1 -and (Test-Path -LiteralPath $exe)) "36Note ouvert : désinstallation refusée"
    }
    finally {
        Stop-Process -Id $ouvert.Id -Force -ErrorAction SilentlyContinue
        $ouvert.WaitForExit(5000) | Out-Null
    }

    # --- Mise à jour qui échoue juste avant l'échange des dossiers : rien de changé (FR-093).
    $hashV1 = (Get-FileHash (Join-Path $installe '36note-mcp.exe')).Hash
    $r = Invoke-Script (Join-Path $archive2 'installer.ps1') ($communs + @('-SansInscription', '-EssaiEchecAvantEchange'))
    Test-Que ($r.Code -eq 1 -and $r.Texte -match 'annulée') "échec avant l'échange : refus clair ($($r.Texte))"
    Test-Que ((Get-FileHash (Join-Path $installe '36note-mcp.exe')).Hash -eq $hashV1) "échec avant l'échange : ancienne version intacte"
    Test-Que (-not (Test-Path -LiteralPath "$installe.nouveau") -and -not (Test-Path -LiteralPath "$installe.ancien")) "échec avant l'échange : aucun dossier voisin laissé"

    # --- Mise à jour par-dessus (atomique : dossier voisin puis renommage), fichier de
    # l'utilisateur gardé.
    Set-Content -LiteralPath (Join-Path $installe 'garde.txt') -Value 'à moi aussi' -Encoding UTF8
    $r = Invoke-Script (Join-Path $archive2 'installer.ps1') ($communs + @('-SansInscription'))
    Test-Que ($r.Code -eq 0 -and $r.Texte -match 'mis à jour') "mise à jour : code 0 et message ($($r.Texte))"
    Test-Que ((Get-FileHash (Join-Path $installe '36note-mcp.exe')).Hash -eq (Get-FileHash (Join-Path $archive2 '36note-mcp.exe')).Hash) "mise à jour : programme remplacé"
    Test-Que (@(Get-ChildItem -LiteralPath $installe -Filter '*.nouveau').Count -eq 0) "mise à jour : aucun fichier .nouveau laissé"
    Test-Que (Test-Path -LiteralPath (Join-Path $bureau '36Note.lnk')) "mise à jour : raccourcis du bureau gardés"
    Test-Que (Test-Path -LiteralPath (Join-Path $installe 'garde.txt')) "mise à jour : fichier de l'utilisateur gardé"
    Test-Que (-not (Test-Path -LiteralPath "$installe.nouveau") -and -not (Test-Path -LiteralPath "$installe.ancien")) "mise à jour : aucun dossier voisin laissé"
    Remove-Item -LiteralPath (Join-Path $installe 'garde.txt')
    Test-Que ((Get-Empreinte $notes) -eq $empreinteNotes) "notes intactes après mise à jour"

    # --- Mise à jour interrompue entre les deux renommages (coupure simulée) : réparée au
    # lancement suivant.
    Rename-Item -LiteralPath $installe -NewName '36Note.ancien'
    $r = Invoke-Script (Join-Path $archive2 'installer.ps1') ($communs + @('-SansInscription'))
    Test-Que ($r.Code -eq 0 -and $r.Texte -match 'interrompue') "mise à jour interrompue : réparée ($($r.Texte))"
    Test-Que ((Test-Path -LiteralPath $exe) -and -not (Test-Path -LiteralPath "$installe.ancien")) "mise à jour interrompue : installation remise en place"

    # --- Désinstallation : un fichier de l'utilisateur dans le dossier des programmes et un
    # raccourci du même nom vers une autre copie restent.
    $autre = Join-Path $racine 'autre-copie'
    New-Item -ItemType Directory -Path $autre -Force | Out-Null
    $autreMenu = Join-Path $profil 'Autre menu'
    New-Raccourci36 (Join-Path $autreMenu '36Note.lnk') (Join-Path $autre '36note.exe') '' 0 'autre copie'
    Set-Content -LiteralPath (Join-Path $installe 'mon-fichier.txt') -Value 'à moi' -Encoding UTF8
    $r = Invoke-Script (Join-Path $installe 'desinstaller.ps1') (@('-Destination', $installe, '-MenuDemarrer', $autreMenu, '-DossierBureau', $bureau, '-SansInscription', '-Silencieux'))
    Test-Que ($r.Code -eq 0) "désinstallation (1) : code 0 ($($r.Texte))"
    Test-Que (Test-Path -LiteralPath (Join-Path $autreMenu '36Note.lnk')) "raccourci vers une autre copie gardé"
    Test-Que (-not (Test-Path -LiteralPath (Join-Path $bureau '36Note.lnk'))) "raccourci du bureau retiré"
    Test-Que (-not (Test-Path -LiteralPath $exe)) "programme retiré"
    Test-Que (Test-Path -LiteralPath (Join-Path $installe 'mon-fichier.txt')) "fichier de l'utilisateur gardé, dossier gardé"
    Test-Que ($r.Texte -match 'conservées') "message : notes conservées"
    Test-Que ((Get-Empreinte $notes) -eq $empreinteNotes) "notes intactes après désinstallation"

    # --- Réinstallation puis désinstallation complète.
    Remove-Item -LiteralPath (Join-Path $installe 'mon-fichier.txt')
    $r = Invoke-Script (Join-Path $archive 'installer.ps1') ($communs + @('-SansInscription'))
    Test-Que ($r.Code -eq 0) "réinstallation : code 0"
    # Sans -Destination : desinstaller.ps1 vise son propre dossier (FR-093).
    $r = Invoke-Script (Join-Path $installe 'desinstaller.ps1') (@('-MenuDemarrer', $menu, '-DossierBureau', $bureau, '-SansInscription', '-Silencieux'))
    Test-Que ($r.Code -eq 0) "désinstallation (2), dossier du script : code 0 ($($r.Texte))"
    Test-Que (-not (Test-Path -LiteralPath $installe)) "dossier des programmes retiré"
    Test-Que (@(Get-ChildItem -LiteralPath $menu -Filter '*.lnk').Count -eq 0) "raccourcis du menu retirés"
    Test-Que ((Get-Empreinte $notes) -eq $empreinteNotes) "notes intactes à la fin"

    # --- Garde-fous.
    $etranger = Join-Path $racine 'pas-une-installation'
    New-Item -ItemType Directory -Path $etranger -Force | Out-Null
    Copy-Item -LiteralPath $ping -Destination (Join-Path $etranger '36note.exe')
    $r = Invoke-Script (Join-Path $archive 'desinstaller.ps1') (@('-Destination', $etranger, '-MenuDemarrer', $menu, '-DossierBureau', $bureau, '-SansInscription', '-Silencieux'))
    Test-Que ($r.Code -eq 1 -and (Test-Path -LiteralPath (Join-Path $etranger '36note.exe'))) "dossier sans témoin : rien retiré"
    $r = Invoke-Script (Join-Path $archive 'desinstaller.ps1') (@('-MenuDemarrer', $menu, '-DossierBureau', $bureau, '-SansInscription', '-Silencieux'))
    Test-Que ($r.Code -eq 1 -and (Test-Path -LiteralPath (Join-Path $archive '36note.exe'))) "desinstaller.ps1 de l'archive (sans témoin) : rien retiré"
    $r = Invoke-Script (Join-Path $archive 'installer.ps1') (@('-Destination', (Join-Path $notes 'Programmes'), '-MenuDemarrer', $menu, '-DossierBureau', $bureau, '-SansInscription'))
    Test-Que ($r.Code -eq 1 -and -not (Test-Path -LiteralPath (Join-Path $notes 'Programmes'))) "installation dans le dossier des notes refusée"
    $r = Invoke-Script (Join-Path $archive 'installer.ps1') (@('-Destination', $profil, '-MenuDemarrer', $menu, '-DossierBureau', $bureau, '-SansInscription'))
    Test-Que ($r.Code -eq 1) "installation dans un dossier qui contient les notes refusée"
    # Dossier des notes placé là où l'installeur range l'ancienne version (« <destination>.ancien ») :
    # refus avant tout renommage ou suppression, notes intactes (FR-119).
    $voisine = Join-Path $racine 'voisine\36Note'
    $notesVoisines = "$voisine.ancien"
    New-Item -ItemType Directory -Path $notesVoisines -Force | Out-Null
    Set-Content -LiteralPath (Join-Path $notesVoisines '36note.json') -Value '{"items":[{"id":"note-voisine","title":"Essai"}]}' -Encoding UTF8
    $empreinteVoisines = Get-Empreinte $notesVoisines
    $env:NOTE36_DONNEES = $notesVoisines
    try {
        $r = Invoke-Script (Join-Path $archive 'installer.ps1') (@('-Destination', $voisine, '-MenuDemarrer', $menu, '-DossierBureau', $bureau, '-SansInscription'))
    }
    finally { $env:NOTE36_DONNEES = $null }
    Test-Que ($r.Code -eq 1 -and $r.Texte -match 'notes') "notes dans « destination.ancien » : installation refusée ($($r.Texte))"
    Test-Que ((Test-Path -LiteralPath $notesVoisines) -and -not (Test-Path -LiteralPath $voisine)) "notes dans « destination.ancien » : ni renommées ni supprimées"
    Test-Que ((Get-Empreinte $notesVoisines) -eq $empreinteVoisines) "notes dans « destination.ancien » : intactes"
    # Dossier des notes choisi dans 36Note (repère emplacement.json, FR-124) : protégé lui aussi,
    # et nommé par le message de la désinstallation, qui n'y touche pas.
    $choisi = Join-Path $racine 'disque-e\Mes notes'
    New-Item -ItemType Directory -Path $choisi -Force | Out-Null
    Set-Content -LiteralPath (Join-Path $choisi '36note.json') -Value '{"items":[{"id":"note-choisie","title":"Essai"}]}' -Encoding UTF8
    $empreinteChoisi = Get-Empreinte $choisi
    $repere = Join-Path $notes 'emplacement.json'
    [System.IO.File]::WriteAllText($repere, (@{ dossier = $choisi } | ConvertTo-Json))
    try {
        $r = Invoke-Script (Join-Path $archive 'installer.ps1') (@('-Destination', (Join-Path $choisi 'Programmes'), '-MenuDemarrer', $menu, '-DossierBureau', $bureau, '-SansInscription'))
        Test-Que ($r.Code -eq 1 -and -not (Test-Path -LiteralPath (Join-Path $choisi 'Programmes'))) "installation dans le dossier des notes choisi refusée ($($r.Texte))"
        $r = Invoke-Script (Join-Path $archive 'installer.ps1') ($communs + @('-SansInscription'))
        Test-Que ($r.Code -eq 0) "dossier choisi : installation, code 0 ($($r.Texte))"
        $r = Invoke-Script (Join-Path $installe 'desinstaller.ps1') (@('-MenuDemarrer', $menu, '-DossierBureau', $bureau, '-SansInscription', '-Silencieux'))
        Test-Que ($r.Code -eq 0 -and $r.Texte -match 'conservées' -and $r.Texte -match 'Mes notes') "désinstallation : le message cite le dossier choisi ($($r.Texte))"
        Test-Que ((Get-Empreinte $choisi) -eq $empreinteChoisi) "dossier des notes choisi intact"
    }
    finally { Remove-Item -LiteralPath $repere -Force }
    $vide = Join-Path $racine 'archive-incomplete'
    New-Item -ItemType Directory -Path $vide -Force | Out-Null
    Copy-Item -LiteralPath (Join-Path $scripts 'installer.ps1'), (Join-Path $scripts 'commun.ps1') -Destination $vide
    $r = Invoke-Script (Join-Path $vide 'installer.ps1') ($communs + @('-SansInscription'))
    Test-Que ($r.Code -eq 1 -and $r.Texte -match 'introuvable') "archive incomplète : refus clair"
    Test-Que ((Get-Empreinte $notes) -eq $empreinteNotes) "notes intactes après les garde-fous"

    # --- Version portable : creer-raccourcis.ps1.
    $r = Invoke-Script (Join-Path $archive 'creer-raccourcis.ps1') (@('-MenuDemarrer', $menu, '-DossierBureau', $bureau, '-Bureau'))
    Test-Que ($r.Code -eq 0) "portable : code 0 ($($r.Texte))"
    $exePortable = Join-Path $archive '36note.exe'
    $l = Get-Lien (Join-Path $menu '36Note Rapide.lnk')
    Test-Que ($l.TargetPath -eq $exePortable -and $l.Arguments -eq '--rapide' -and $l.IconLocation -eq "$exePortable,1") "portable : raccourci rapide vers le dossier de l'archive"
    Test-Que (Test-Path -LiteralPath (Join-Path $bureau '36Note.lnk')) "portable : raccourci du bureau"
    $r = Invoke-Script (Join-Path $archive 'creer-raccourcis.ps1') (@('-MenuDemarrer', $menu, '-DossierBureau', $bureau, '-Retirer'))
    Test-Que ($r.Code -eq 0 -and @(Get-ChildItem -LiteralPath $menu -Filter '*.lnk').Count -eq 0 -and @(Get-ChildItem -LiteralPath $bureau -Filter '*.lnk').Count -eq 0) "portable : raccourcis retirés"
    Test-Que ((Get-Empreinte $notes) -eq $empreinteNotes) "notes intactes après la version portable"
}
catch {
    $echecs.Add("exception : $($_.Exception.Message) ($($_.InvocationInfo.PositionMessage))")
}
finally {
    $env:APPDATA = $appdataAvant
    $env:NOTE36_DONNEES = $donneesAvant
    Remove-Item -LiteralPath $racine -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host "$reussis vérification(s) réussie(s), $($echecs.Count) échec(s)."
$echecs | ForEach-Object { Write-Host "  - $_" }
if ($echecs.Count -gt 0) { exit 1 } else { exit 0 }
