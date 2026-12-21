<#
.SYNOPSIS
    Essai de bout en bout de 36Note-Setup.exe (FR-130), entièrement dans un profil factice.

.DESCRIPTION
    Lance l'installeur publié (programmes embarqués) en mode silencieux avec LOCALAPPDATA,
    APPDATA, USERPROFILE et TEMP redirigés sous un dossier temporaire et NOTE36_ESSAI_PROFIL
    posé ; l'entrée « Applications installées » va sous HKCU\Software\36Note-essais\<nom
    unique>, retirée à la fin. La vraie installation, les vrais raccourcis, la vraie clé de
    registre et les vraies notes ne sont ni lus ni écrits par l'installeur ; ce script vérifie à
    la fin qu'ils n'ont pas bougé (lecture seule). Le dossier du profil factice porte un
    accent : chemins non ASCII dans les raccourcis et le registre.

    Étapes : installation (fichiers, versions, raccourcis relus par WScript.Shell, registre),
    refus tant que 36note-mcp.exe tourne (installation et désinstallation), échec simulé avant
    l'échange, mise à jour par-dessus (programme abîmé remplacé, fichier de l'utilisateur
    gardé), désinstallation par le desinstaller.exe installé, notes factices intactes à chaque
    étape, aucun chemin interdit dans l'installeur.

    Code de sortie 0 si tout passe, 1 sinon.

.PARAMETER Installeur
    Chemin de 36Note-Setup-<version>.exe.

.PARAMETER CheminsInterdits
    Textes qui ne doivent pas figurer dans l'exécutable (chemins du poste) ; le dossier du
    profil réel et la racine du dépôt sont toujours vérifiés.

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File installation\essais\essais-installeur-exe.ps1 -Installeur dist\36Note-Setup-0.1.3.exe
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Installeur,
    [string[]]$CheminsInterdits = @()
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2.0

$Installeur = [System.IO.Path]::GetFullPath($Installeur)
$depot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$nomCle = 'ps1-' + [guid]::NewGuid().ToString('N').Substring(0, 12)
$racine = Join-Path ([System.IO.Path]::GetTempPath()) ("36note-essai-setup-é-" + [guid]::NewGuid().ToString('N'))
$echecs = New-Object System.Collections.Generic.List[string]
$reussis = 0

function Test-Que([bool]$Condition, [string]$Libelle) {
    if ($Condition) { $script:reussis++ } else { $script:echecs.Add($Libelle); Write-Host "ÉCHEC : $Libelle" -ForegroundColor Red }
}

function Get-Empreinte([string]$Dossier) {
    if (-not (Test-Path -LiteralPath $Dossier)) { return '(absent)' }
    $lignes = Get-ChildItem -LiteralPath $Dossier -Recurse -Force -File |
        Sort-Object FullName |
        ForEach-Object { $_.FullName.Substring($Dossier.Length) + ' ' + (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash }
    return ($lignes -join "`n")
}

# État du vrai profil, en lecture seule : fichiers installés, raccourcis, entrée de registre.
function Get-EtatReel {
    $etat = New-Object System.Collections.Generic.List[string]
    $vraiLocal = [Environment]::GetFolderPath('LocalApplicationData')
    $vraiProgrammes = Join-Path $vraiLocal 'Programs\36Note'
    if (Test-Path -LiteralPath $vraiProgrammes) {
        Get-ChildItem -LiteralPath $vraiProgrammes -Force | Sort-Object Name | ForEach-Object { $etat.Add("$($_.Name) $($_.LastWriteTimeUtc.Ticks)") }
    }
    foreach ($dossier in @([Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('Desktop'))) {
        Get-ChildItem -LiteralPath $dossier -Filter '36Note*.lnk' -Force -ErrorAction SilentlyContinue | Sort-Object Name | ForEach-Object { $etat.Add("$($_.FullName) $($_.LastWriteTimeUtc.Ticks)") }
    }
    $cle = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\36Note'
    if (Test-Path -LiteralPath $cle) {
        $p = Get-ItemProperty -LiteralPath $cle
        foreach ($nom in @('DisplayVersion', 'InstallLocation', 'UninstallString', 'EstimatedSize')) {
            $valeur = $null
            if ($p.PSObject.Properties[$nom]) { $valeur = $p.$nom }
            $etat.Add("$nom=$valeur")
        }
    }
    return ($etat -join "`n")
}

# Lance l'installeur (application fenêtrée : Start-Process -Wait) ; rend code et texte.
function Invoke-Exe([string]$Exe, [string[]]$Arguments) {
    $sortie = Join-Path $racine ('sortie-' + [guid]::NewGuid().ToString('N') + '.txt')
    $erreur = "$sortie.err"
    $p = Start-Process -FilePath $Exe -ArgumentList $Arguments -Wait -PassThru -NoNewWindow -RedirectStandardOutput $sortie -RedirectStandardError $erreur
    $texte = ''
    foreach ($f in @($sortie, $erreur)) {
        if (Test-Path -LiteralPath $f) { $texte += [System.IO.File]::ReadAllText($f, [System.Text.Encoding]::UTF8); Remove-Item -LiteralPath $f -Force }
    }
    Write-Verbose "  | $Exe $Arguments -> $($p.ExitCode) : $texte"
    return @{ Code = $p.ExitCode; Texte = $texte }
}

function Get-Lien([string]$Chemin) {
    $shell = New-Object -ComObject WScript.Shell
    return $shell.CreateShortcut($Chemin)
}

$variables = @('NOTE36_ESSAI_PROFIL', 'NOTE36_ESSAI_REGISTRE', 'NOTE36_ESSAI_CHARGE', 'NOTE36_ESSAI_ECHEC_AVANT_ECHANGE', 'NOTE36_DONNEES', 'LOCALAPPDATA', 'APPDATA', 'USERPROFILE', 'TEMP', 'TMP')
$avant = @{}
foreach ($v in $variables) { $avant[$v] = [Environment]::GetEnvironmentVariable($v, 'Process') }
$vraiProfil = $env:USERPROFILE
$etatReelAvant = Get-EtatReel
$cleEssai = "HKCU:\Software\36Note-essais\$nomCle"
$ouvert = $null
try {
    Test-Que (Test-Path -LiteralPath $Installeur) "installeur présent : $Installeur"

    # --- Aucun chemin du poste dans l'installeur.
    $octets = [System.IO.File]::ReadAllBytes($Installeur)
    $ansi = [System.Text.Encoding]::GetEncoding(28591).GetString($octets)
    $unicode = [System.Text.Encoding]::Unicode.GetString($octets)
    foreach ($interdit in @($vraiProfil, $depot, ($depot -replace '\\', '/')) + $CheminsInterdits) {
        if (-not $interdit) { continue }
        $trouve = $ansi.IndexOf($interdit, [System.StringComparison]::OrdinalIgnoreCase) -ge 0 -or $unicode.IndexOf($interdit, [System.StringComparison]::OrdinalIgnoreCase) -ge 0
        Test-Que (-not $trouve) "aucun « $interdit » dans l'installeur"
    }

    # --- Profil factice, notes inventées.
    $local = Join-Path $racine 'Local'
    $roaming = Join-Path $racine 'Roaming'
    $utilisateur = Join-Path $racine 'Utilisateur'
    $temp = Join-Path $racine 'Temp'
    $notes = Join-Path $roaming '36Note'
    $brouillon = Join-Path $racine 'donnees-du-connecteur'
    foreach ($d in @($local, $roaming, $utilisateur, $temp, (Join-Path $notes 'images'), $brouillon)) { New-Item -ItemType Directory -Path $d -Force | Out-Null }
    Set-Content -LiteralPath (Join-Path $notes '36note.json') -Value '{"items":[{"id":"note-inventee","title":"Essai"}]}' -Encoding UTF8
    Set-Content -LiteralPath (Join-Path $notes 'images\image-inventee.img') -Value 'chiffre-invente' -Encoding UTF8
    $empreinteNotes = Get-Empreinte $notes
    $env:NOTE36_ESSAI_PROFIL = $racine
    $env:NOTE36_ESSAI_REGISTRE = $nomCle
    $env:NOTE36_ESSAI_CHARGE = $null
    $env:NOTE36_ESSAI_ECHEC_AVANT_ECHANGE = $null
    $env:NOTE36_DONNEES = $null
    $env:LOCALAPPDATA = $local
    $env:APPDATA = $roaming
    $env:USERPROFILE = $utilisateur
    $env:TEMP = $temp
    $env:TMP = $temp
    $programmes = Join-Path $local 'Programs\36Note'
    $menu = Join-Path $roaming 'Microsoft\Windows\Start Menu\Programs'
    $bureau = Join-Path $utilisateur 'Desktop'
    $exe = Join-Path $programmes '36note.exe'
    $mcp = Join-Path $programmes '36note-mcp.exe'
    $desinstalleur = Join-Path $programmes 'desinstaller.exe'

    # --- Version de l'installeur : les programmes embarqués et l'entrée doivent porter la même
    # (un NOTE36_BINAIRES périmé embarquerait d'anciens programmes).
    $v = Invoke-Exe $Installeur @('--version')
    $version = ($v.Texte.Trim() -replace '^36note-installeur\s+', '')
    Test-Que ($v.Code -eq 0 -and $version -match '^\d+\.\d+\.\d+$') "installeur --version ($($v.Texte))"

    # --- Installation silencieuse.
    $r = Invoke-Exe $Installeur @('--silencieux')
    Test-Que ($r.Code -eq 0 -and $r.Texte -match 'installé dans') "installation : code 0 ($($r.Texte))"
    foreach ($f in @('36note.exe', '36note-mcp.exe', 'desinstaller.exe', 'LISEZ-MOI.txt', '.36note-installation')) {
        Test-Que (Test-Path -LiteralPath (Join-Path $programmes $f)) "installé : $f"
    }
    Test-Que ((Get-FileHash $desinstalleur).Hash -eq (Get-FileHash $Installeur).Hash) "desinstaller.exe = l'installeur"
    $v = Invoke-Exe $exe @('--version')
    Test-Que ($v.Code -eq 0 -and $v.Texte.Trim() -eq "36note $version") "36note.exe --version = 36note $version ($($v.Texte))"
    $v = Invoke-Exe $mcp @('--version')
    Test-Que ($v.Code -eq 0 -and $v.Texte.Trim() -eq "36note-mcp $version") "36note-mcp.exe --version = 36note-mcp $version ($($v.Texte))"
    $hashMcp = (Get-FileHash $mcp).Hash
    foreach ($dossier in @($menu, $bureau)) {
        $l1 = Get-Lien (Join-Path $dossier '36Note.lnk')
        $l2 = Get-Lien (Join-Path $dossier '36Note Rapide.lnk')
        Test-Que (Test-Path -LiteralPath (Join-Path $dossier '36Note.lnk')) "raccourci 36Note dans $dossier"
        Test-Que ($l1.TargetPath -eq $exe -and $l1.Arguments -eq '' -and $l1.IconLocation -eq "$exe,0") "raccourci 36Note : cible, icône 0 ($($l1.TargetPath) | $($l1.IconLocation))"
        Test-Que ($l2.TargetPath -eq $exe -and $l2.Arguments -eq '--rapide' -and $l2.IconLocation -eq "$exe,1") "raccourci 36Note Rapide : --rapide, icône 1 ($($l2.Arguments) | $($l2.IconLocation))"
        Test-Que ($l1.WorkingDirectory -eq $programmes -and $l1.Description -eq '36Note : notes chiffrées') "raccourci : dossier de travail, description"
    }
    $cle = "$cleEssai\Uninstall\36Note"
    Test-Que (Test-Path -LiteralPath $cle) "entrée d'essai écrite"
    if (Test-Path -LiteralPath $cle) {
        $e = Get-ItemProperty -LiteralPath $cle
        Test-Que ($e.DisplayName -eq '36Note' -and $e.Publisher -eq '36Note') "entrée : nom, éditeur"
        Test-Que ($e.DisplayVersion -eq $version) "entrée : version $version ($($e.DisplayVersion))"
        Test-Que ($e.InstallLocation -eq $programmes -and $e.DisplayIcon -eq "$exe,0") "entrée : emplacement, icône"
        Test-Que ($e.UninstallString -eq "`"$desinstalleur`" --desinstaller") "entrée : UninstallString ($($e.UninstallString))"
        Test-Que ($e.QuietUninstallString -eq "`"$desinstalleur`" --desinstaller --silencieux") "entrée : QuietUninstallString"
        Test-Que ($e.NoModify -eq 1 -and $e.NoRepair -eq 1 -and $e.EstimatedSize -gt 1000) "entrée : NoModify, NoRepair, EstimatedSize ($($e.EstimatedSize))"
    }
    Test-Que ((Get-Empreinte $notes) -eq $empreinteNotes) "notes intactes après installation"

    # --- Le connecteur tourne : mise à jour et désinstallation refusées, rien de changé.
    $avantRefus = Get-Empreinte $programmes
    $info = New-Object System.Diagnostics.ProcessStartInfo
    $info.FileName = $mcp
    $info.UseShellExecute = $false
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.CreateNoWindow = $true
    $info.EnvironmentVariables['NOTE36_DONNEES'] = $brouillon
    $ouvert = [System.Diagnostics.Process]::Start($info)
    Start-Sleep -Milliseconds 800
    Test-Que (-not $ouvert.HasExited) "36note-mcp.exe tourne pendant l'essai"
    $r = Invoke-Exe $Installeur @('--silencieux')
    Test-Que ($r.Code -eq 1 -and $r.Texte -match 'ouvert') "connecteur ouvert : mise à jour refusée ($($r.Texte))"
    $r = Invoke-Exe $desinstalleur @('--desinstaller', '--silencieux')
    Test-Que ($r.Code -eq 1 -and $r.Texte -match 'ouvert') "connecteur ouvert : désinstallation refusée ($($r.Texte))"
    $ouvert.StandardInput.Close()
    if (-not $ouvert.WaitForExit(5000)) { $ouvert.Kill(); $ouvert.WaitForExit(5000) | Out-Null }
    $ouvert = $null
    Test-Que ((Get-Empreinte $programmes) -eq $avantRefus) "connecteur ouvert : rien de changé"
    Test-Que (-not (Test-Path -LiteralPath "$programmes.nouveau")) "connecteur ouvert : aucun dossier voisin"

    # --- Échec simulé juste avant l'échange : rien de changé.
    $env:NOTE36_ESSAI_ECHEC_AVANT_ECHANGE = '1'
    $r = Invoke-Exe $Installeur @('--silencieux')
    $env:NOTE36_ESSAI_ECHEC_AVANT_ECHANGE = $null
    Test-Que ($r.Code -eq 1 -and $r.Texte -match 'annulée') "échec avant l'échange : refus clair ($($r.Texte))"
    Test-Que ((Get-Empreinte $programmes) -eq $avantRefus) "échec avant l'échange : ancienne version intacte"
    Test-Que (-not (Test-Path -LiteralPath "$programmes.nouveau") -and -not (Test-Path -LiteralPath "$programmes.ancien")) "échec avant l'échange : aucun dossier voisin"

    # --- Mise à jour par-dessus.
    [System.IO.File]::AppendAllText($mcp, 'abime')
    Set-Content -LiteralPath (Join-Path $programmes 'garde.txt') -Value 'à moi aussi' -Encoding UTF8
    $r = Invoke-Exe $Installeur @('--silencieux', '--sans-bureau')
    Test-Que ($r.Code -eq 0 -and $r.Texte -match 'mis à jour') "mise à jour : code 0 et message ($($r.Texte))"
    Test-Que ((Get-FileHash $mcp).Hash -eq $hashMcp) "mise à jour : programme abîmé remplacé"
    Test-Que (Test-Path -LiteralPath (Join-Path $programmes 'garde.txt')) "mise à jour : fichier de l'utilisateur gardé"
    Test-Que (Test-Path -LiteralPath (Join-Path $bureau '36Note.lnk')) "mise à jour : raccourcis du bureau gardés"
    Test-Que (-not (Test-Path -LiteralPath "$programmes.nouveau") -and -not (Test-Path -LiteralPath "$programmes.ancien")) "mise à jour : aucun dossier voisin"
    Remove-Item -LiteralPath (Join-Path $programmes 'garde.txt')
    Test-Que ((Get-Empreinte $notes) -eq $empreinteNotes) "notes intactes après mise à jour"

    # --- Désinstallation par le désinstalleur installé.
    $r = Invoke-Exe $desinstalleur @('--desinstaller', '--silencieux')
    Test-Que ($r.Code -eq 0 -and $r.Texte -match 'conservées') "désinstallation : code 0 et notes conservées ($($r.Texte))"
    Test-Que ($r.Texte.Contains($notes)) "désinstallation : le message cite le dossier des notes"
    Test-Que (-not (Test-Path -LiteralPath $programmes)) "dossier des programmes retiré"
    Test-Que (@(Get-ChildItem -LiteralPath $menu -Filter '*.lnk').Count -eq 0 -and @(Get-ChildItem -LiteralPath $bureau -Filter '*.lnk').Count -eq 0) "raccourcis retirés"
    Test-Que (-not (Test-Path -LiteralPath $cle)) "entrée d'essai retirée"
    Test-Que ((Get-Empreinte $notes) -eq $empreinteNotes) "notes intactes à la fin"

    # --- Hors d'une installation, --desinstaller ne retire rien ; le désinstalleur laissé dans
    # le dossier temporaire est purgé.
    Start-Sleep -Milliseconds 500
    $r = Invoke-Exe $Installeur @('--desinstaller', '--silencieux')
    Test-Que ($r.Code -eq 1 -and $r.Texte -match 'rien n') "installeur hors installation : rien retiré ($($r.Texte))"
    Test-Que (@(Get-ChildItem -LiteralPath $temp -Filter '36Note-desinstalleur-*').Count -eq 0) "dossier temporaire purgé"
}
catch {
    $echecs.Add("exception : $($_.Exception.Message) ($($_.InvocationInfo.PositionMessage))")
}
finally {
    if ($ouvert -and -not $ouvert.HasExited) { $ouvert.Kill() }
    foreach ($v in $variables) { [Environment]::SetEnvironmentVariable($v, $avant[$v], 'Process') }
    if (Test-Path -LiteralPath $cleEssai) { Remove-Item -LiteralPath $cleEssai -Recurse -Force }
    $racineEssais = 'HKCU:\Software\36Note-essais'
    if ((Test-Path -LiteralPath $racineEssais) -and @(Get-ChildItem -LiteralPath $racineEssais).Count -eq 0) { Remove-Item -LiteralPath $racineEssais -Force }
    Remove-Item -LiteralPath $racine -Recurse -Force -ErrorAction SilentlyContinue
}
Test-Que ((Get-EtatReel) -eq $etatReelAvant) "vraie installation, vrais raccourcis et vraie entrée inchangés"
Test-Que (-not (Test-Path -LiteralPath "HKCU:\Software\36Note-essais\$nomCle")) "clé d'essai nettoyée"

Write-Host "$reussis vérification(s) réussie(s), $($echecs.Count) échec(s)."
$echecs | ForEach-Object { Write-Host "  - $_" }
if ($echecs.Count -gt 0) { exit 1 } else { exit 0 }
