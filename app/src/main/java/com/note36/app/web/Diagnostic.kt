package com.note36.app.web

import android.content.Context
import android.os.Build
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * Une page de diagnostic qui **n'utilise pas une ligne de JavaScript**.
 *
 * ## Pourquoi elle existe
 * Quand la page principale « ne fait rien », tout ce qu'on ajoute *dans* cette page est invisible :
 * si le JavaScript est en cause, il ne peut pas se signaler lui-même. Il fallait donc un chemin
 * qui ne dépende ni du script, ni de `fetch`, ni de la politique de sécurité du contenu appliquée
 * à l'application — seulement du HTML que le navigateur affiche.
 *
 * Elle répond à trois questions, dans cet ordre, et c'est l'ordre qui compte :
 * 1. **Le téléphone reçoit-il quelque chose ?** Le journal liste les requêtes réellement servies,
 *    avec leur statut et leur durée. Si la tentative d'appairage n'y figure pas, le problème est
 *    entre le navigateur et le téléphone, pas dans le code du pont.
 * 2. **Quelle version tourne réellement ?** Trois échanges ont été brouillés par le doute.
 * 3. **Le code fonctionne-t-il, hors de tout JavaScript ?** Un formulaire HTML nu, soumis par le
 *    navigateur lui-même.
 *
 * ## Ce qu'elle ne fait pas
 * Elle **ne délivre aucun jeton**. Un code juste donne « code reconnu », rien de plus : la page
 * de diagnostic ne doit pas devenir une seconde porte d'entrée. Elle consomme les mêmes compteurs
 * d'essais que l'appairage réel, et son formulaire porte un jeton à usage unique.
 */
object Diagnostic {

    /**
     * Jetons de formulaire encore valables.
     *
     * Ils remplacent le contrôle d'origine : un site tiers peut fabriquer un formulaire vers notre
     * adresse, mais il ne peut pas lire cette page, donc il ne peut pas connaître ces jetons. C'est
     * la défense classique contre la falsification de requête, et elle ne dépend d'aucun en-tête
     * que le navigateur choisirait de poser ou non — ce qui compte, puisqu'un formulaire envoie
     * parfois `Origin: null`.
     *
     * ⚠️ **Plusieurs jetons, pas un seul.** Un navigateur charge parfois la même page deux fois
     * (préchargement, rechargement spéculatif). Avec un unique jeton global, la seconde requête
     * périmait celui que le formulaire affiché venait de recevoir, et une soumission parfaitement
     * légitime répondait « formulaire périmé ». On garde donc les huit derniers.
     */
    private val jetons = java.util.concurrent.ConcurrentLinkedDeque<String>()

    private fun nouveauJeton(): String {
        val octets = ByteArray(16)
        java.security.SecureRandom().nextBytes(octets)
        val jeton = octets.joinToString("") { "%02x".format(it) }
        jetons.addLast(jeton)
        while (jetons.size > JETONS_GARDES) jetons.pollFirst()
        return jeton
    }

    private fun jetonValide(fourni: String): Boolean =
        fourni.isNotEmpty() && jetons.any {
            java.security.MessageDigest.isEqual(
                it.toByteArray(Charsets.UTF_8), fourni.toByteArray(Charsets.UTF_8)
            )
        }

    private const val JETONS_GARDES = 8

    fun page(
        context: Context,
        appairage: Pairing,
        resultat: String? = null,
        requete: HttpRequest? = null
    ): HttpResponse {
        val jetonFormulaire = nouveauJeton()
        val version = try {
            val info = context.packageManager.getPackageInfo(context.packageName, 0)
            "${info.versionName}"
        } catch (e: Exception) {
            "inconnue"
        }
        val heure = SimpleDateFormat("HH:mm:ss", Locale.FRANCE)

        val lignes = WebBridge.traces().joinToString("\n") { trace ->
            val quand = heure.format(Date(trace.instant))
            val statut = if (trace.statut == 0) "—" else trace.statut.toString()
            "<tr><td>$quand</td><td>${echapper(trace.methode)}</td>" +
                "<td>${echapper(trace.chemin)}</td><td>$statut</td><td>${trace.dureeMs} ms</td></tr>"
        }.ifBlank { "<tr><td colspan=\"5\">Aucune requête servie pour l'instant.</td></tr>" }

        val bloc = resultat?.let { "<p class=\"resultat\">${echapper(it)}</p>" } ?: ""

        // Plusieurs adresses possibles : Wi-Fi, câble USB, Bluetooth. Les afficher toutes est le
        // moyen le plus court de répondre à « je ne sais pas quoi taper dans le navigateur ».
        val adresses = WebBridge.etat.value.adresses
            .joinToString("<br>") { "${echapper(it.libelle)} : ${echapper(it.url)}" }
            .ifBlank { "inconnue" }

        val interessants = listOf("host", "origin", "referer", "content-type", "user-agent")
        val entetes = interessants.joinToString("\n") { nom ->
            val valeur = requete?.header(nom)
            "<tr><td>${echapper(nom)}</td><td>${echapper(valeur ?: "(absent)")}</td></tr>"
        }

        val html = """
<!DOCTYPE html>
<html lang="fr">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>36Note — diagnostic</title>
<style>
 body { font: 15px/1.5 system-ui, sans-serif; background:#14161a; color:#e6e8eb;
        margin:0; padding:24px; }
 h1 { font-size:20px; margin:0 0 4px; }
 h2 { font-size:15px; margin:28px 0 8px; color:#9aa0a6; text-transform:uppercase;
      letter-spacing:.05em; }
 table { border-collapse:collapse; width:100%; max-width:760px; }
 td, th { border-bottom:1px solid #2c3037; padding:6px 10px; text-align:left;
          font-family:ui-monospace, monospace; font-size:13px; }
 dl { max-width:760px; }
 dt { color:#9aa0a6; font-size:13px; }
 dd { margin:0 0 10px; font-family:ui-monospace, monospace; }
 input { font:inherit; padding:10px; border-radius:10px; border:1px solid #2c3037;
         background:#1c1f24; color:#e6e8eb; width:180px; letter-spacing:6px;
         text-align:center; }
 button { font:inherit; padding:10px 20px; border:none; border-radius:999px;
          background:#0b57d0; color:#fff; cursor:pointer; margin-left:8px; }
 .resultat { background:#1c1f24; border-left:4px solid #0b57d0; padding:12px 16px;
             max-width:760px; border-radius:0 10px 10px 0; }
 .note { color:#9aa0a6; font-size:13px; max-width:760px; }
</style>
</head>
<body>
<h1>36Note — diagnostic du pont</h1>
<p class="note">Cette page n'utilise aucun JavaScript. Si elle s'affiche et que le formulaire
ci-dessous fonctionne alors que la page d'accueil ne réagit pas, la panne est dans le script de
la page, pas dans le serveur ni dans le réseau.</p>

<h2>Ce que voit le téléphone</h2>
<dl>
  <dt>Version de l'application</dt><dd>$version</dd>
  <dt>Appareil</dt><dd>${echapper(Build.MANUFACTURER)} ${echapper(Build.MODEL)} — Android ${Build.VERSION.RELEASE}</dd>
  <dt>Adresses du pont</dt><dd>$adresses</dd>
  <dt>Navigateurs appairés</dt><dd>${appairage.nombreClients}</dd>
  <dt>Appairage bloqué (trop d'essais)</dt><dd>${if (appairage.sature()) "OUI" else "non"}</dd>
</dl>

<h2>Ce que votre navigateur envoie</h2>
<table>
<tr><th>en-tête</th><th>valeur reçue par le téléphone</th></tr>
$entetes
</table>
<p class="note">Ces valeurs sont celles que le téléphone a réellement lues. Trois versions ont été
perdues faute de pouvoir les regarder.</p>

<h2>Vérifier le code, sans JavaScript</h2>
$bloc
<form method="POST" action="/diagnostic">
  <input type="hidden" name="jeton" value="$jetonFormulaire">
  <input name="code" inputmode="numeric" maxlength="6" placeholder="000000" autocomplete="off">
  <button type="submit">Vérifier</button>
</form>
<p class="note">Cette vérification ne connecte pas le navigateur : elle dit seulement si le code
est reconnu. Elle consomme un essai, comme une vraie tentative.</p>

<h2>Dernières requêtes reçues par le téléphone</h2>
<table>
<tr><th>heure</th><th>méthode</th><th>chemin</th><th>statut</th><th>durée</th></tr>
$lignes
</table>
<p class="note">Une tentative de connexion depuis la page d'accueil doit apparaître ici en
<code>POST /api/appairer</code>. Si elle n'y figure pas, la requête n'est jamais partie du
navigateur.</p>
</body>
</html>
""".trimIndent()

        return HttpResponse.htmlDiagnostic(html)
    }

    /** Vérifie un code soumis par le formulaire. Ne délivre jamais de jeton d'accès. */
    fun verifier(context: Context, appairage: Pairing, requete: HttpRequest): HttpResponse {
        val corpsFormulaire = requete.bodyText
        if (!jetonValide(champ(corpsFormulaire, "jeton"))) {
            return page(
                context, appairage,
                "Formulaire périmé : rechargez la page et réessayez.", requete
            )
        }
        val code = champ(corpsFormulaire, "code")
        val reconnu = appairage.verifierSansAppairer(code)
        val message = when {
            appairage.sature() ->
                "Appairage bloqué : trop d'essais. Touchez ⟳ sur le téléphone pour repartir."
            reconnu -> "Code reconnu. Le serveur et le réseau fonctionnent : si la page d'accueil " +
                "ne réagit pas, la panne est dans son script."
            else -> "Code non reconnu. Vérifiez le code affiché sur le téléphone — il change " +
                "quand on touche ⟳."
        }
        return page(context, appairage, message, requete)
    }

    /** Extrait un champ d'un corps `application/x-www-form-urlencoded`. */
    private fun champ(corps: String, nom: String): String {
        for (paire in corps.split('&')) {
            val egal = paire.indexOf('=')
            if (egal <= 0) continue
            if (paire.substring(0, egal) == nom) {
                return try {
                    java.net.URLDecoder.decode(paire.substring(egal + 1), "UTF-8")
                } catch (e: Exception) {
                    ""
                }
            }
        }
        return ""
    }

    private fun echapper(valeur: String): String = valeur
        .replace("&", "&amp;")
        .replace("<", "&lt;")
        .replace(">", "&gt;")
        .replace("\"", "&quot;")
        .replace("'", "&#39;")
}
