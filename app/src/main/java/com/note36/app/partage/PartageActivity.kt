package com.note36.app.partage

import android.content.Intent
import com.note36.app.util.Biometrics
import com.note36.app.data.Crypto
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.KeyboardActions
import android.net.Uri
import android.os.Bundle
import android.widget.Toast
import androidx.fragment.app.FragmentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Close
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.TextButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.IntentCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.Lifecycle
import com.note36.app.MainActivity
import com.note36.app.Note36App
import com.note36.app.data.Block
import com.note36.app.data.ImageRef
import com.note36.app.data.ImageStore
import com.note36.app.data.Item
import com.note36.app.data.ItemType
import com.note36.app.data.debut
import com.note36.app.ui.theme.Note36Theme
import com.note36.app.ui.theme.Palette
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * « Partager → 36Note » depuis n'importe quelle application : on choisit **dans quelle note**
 * ajouter, et le contenu est posé **à la suite** de ce qu'elle contient déjà.
 *
 * ## Ce qui arrive ici, et où ça repart
 * - Un lien, un texte, un tweet, une vidéo : écran de choix de la note.
 * - Une image : même écran, l'image devient un bloc Image.
 * - Un fichier à importer (sauvegarde `.36note`, Word, HTML…) : ce n'est pas un contenu qu'on
 *   ajoute à une note mais une importation, que l'écran principal sait faire. Il lui est
 *   transmis tel quel, avec la permission de lecture.
 * - Une cible de partage directe (une note précise, dans la rangée du haut du menu) : pas de
 *   choix à faire, le contenu est ajouté aussitôt.
 * - Une note **protégée et fermée** : son mot de passe (ou l'empreinte, si elle est configurée
 *   pour elle) est demandé, le contenu est ajouté chiffré, puis la note est **aussitôt
 *   refermée**. Un partage ne doit jamais laisser un coffre ouvert derrière lui.
 *
 * `FragmentActivity` et non `ComponentActivity` : c'est ce qu'exige la fenêtre d'empreinte.
 */
class PartageActivity : FragmentActivity() {

    private val app get() = application as Note36App

    internal companion object {
        /**
         * Roue d'attente animée. Coupée par les tests : sous Robolectric, une animation sans fin
         * empêche la file de messages de jamais se vider, et le test attend pour toujours.
         */
        @Volatile
        var roueAnimee = true
    }

    /** Ce qu'une autre application nous a confié. */
    internal class Recu(
        val texte: String?,
        val sujet: String?,
        val image: Uri?
    ) {
        val url: String? get() = Partage.premiereUrl(texte)
    }

    internal var enCours by mutableStateOf(false)
        private set

    /**
     * Destination choisie pour un lien, en attente de la réponse à « Ajouter l'aperçu ? ».
     * `note` nulle : une note neuve.
     */
    private class Question(val note: Item?)

    private var question by mutableStateOf<Question?>(null)

    /** L'aperçu a-t-il été demandé pour ce partage ? Sert au message d'attente. */
    private var apercuDemande by mutableStateOf(false)

    /** Note protégée choisie, dont on attend le mot de passe. */
    private var aDeverrouiller by mutableStateOf<Item?>(null)
    private var erreurMotDePasse by mutableStateOf<String?>(null)
    private var verification by mutableStateOf(false)

    /**
     * Coffre ouvert **par ce partage** : il sera refermé dès le contenu écrit, ou à la fermeture
     * de l'écran. Un coffre déjà ouvert dans 36Note avant le partage n'est pas concerné — le
     * refermer surprendrait qui était en train de s'en servir.
     */
    private var ouvertIci: String? = null

    private var recuCourant: Recu? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val recu = lire(intent) ?: run {
            finish()
            return
        }

        recuCourant = recu
        enableEdgeToEdge()
        setContent {
            val themeMode by app.settings.themeMode.collectAsState()
            val dynamique by app.settings.dynamicColor.collectAsState()
            val notes by app.repository.items.collectAsState()
            Note36Theme(themeMode = themeMode, dynamicColor = dynamique) {
                Surface(modifier = Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
                    ChoixDeLaNote(
                        recu = recu,
                        notes = notes,
                        apercuDemande = apercuDemande,
                        enCours = enCours,
                        verrouillee = { app.access.isLocked(it) },
                        cheminDe = ::chemin,
                        onChoisir = { choisir(recu, it) },
                        onNouvelle = { demander(recu, null) },
                        onFermer = ::finish
                    )

                    aDeverrouiller?.let { note ->
                        FenetreDeverrouillage(
                            note = note,
                            nomDuCoffre = nomDuCoffre(note),
                            erreur = erreurMotDePasse,
                            verification = verification,
                            empreintePossible = empreintePossible(note),
                            onMotDePasse = { motDePasse -> essayerMotDePasse(recu, note, motDePasse) },
                            onEmpreinte = { essayerEmpreinte(recu, note) },
                            onAnnuler = {
                                aDeverrouiller = null
                                erreurMotDePasse = null
                            }
                        )
                    }

                    question?.let { enAttente ->
                        QuestionApercu(
                            onOui = {
                                question = null
                                deposer(recu, enAttente.note, apercu = true)
                            },
                            onNon = {
                                question = null
                                deposer(recu, enAttente.note, apercu = false)
                            },
                            // Fermer la fenêtre n'ajoute rien : on revient au choix de la note.
                            onAnnuler = { question = null }
                        )
                    }
                }
            }
        }

        // Cible de partage directe : la note est déjà choisie. Une note disparue ou refermée
        // entre-temps retombe simplement sur l'écran de choix.
        if (savedInstanceState == null) {
            val directe = RaccourcisPartage.noteDe(intent.getStringExtra(ShortcutManagerCompat.EXTRA_SHORTCUT_ID))
            app.repository.find(directe)
                ?.takeIf { it.isNote && !app.access.isLocked(it) }
                ?.let { demander(recu, it) }
        }
    }

    /**
     * Trie l'intention reçue. `null` si rien n'est exploitable, ou si le contenu a été transmis à
     * l'écran principal — dans les deux cas l'activité n'a plus rien à faire.
     */
    private fun lire(intent: Intent?): Recu? {
        if (intent?.action != Intent.ACTION_SEND) return null
        val type = intent.type.orEmpty()
        val flux = IntentCompat.getParcelableExtra(intent, Intent.EXTRA_STREAM, Uri::class.java)
        val texte = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString()?.takeIf { it.isNotBlank() }
        val sujet = intent.getStringExtra(Intent.EXTRA_SUBJECT)?.takeIf { it.isNotBlank() }

        if (flux != null && type.startsWith("image/")) return Recu(texte, sujet, flux)

        // Un fichier, ou une sauvegarde .36note envoyée comme texte : c'est une importation.
        val sauvegarde = texte?.trimStart()?.removePrefix("\uFEFF")?.startsWith("{") == true
        if (flux != null || sauvegarde) {
            transmettreALImport(intent, flux)
            return null
        }

        if (texte == null) {
            Toast.makeText(this, "Rien à ajouter dans 36Note", Toast.LENGTH_SHORT).show()
            return null
        }
        return Recu(texte, sujet, null)
    }

    private fun transmettreALImport(recu: Intent, flux: Uri?) {
        val suite = Intent(this, MainActivity::class.java).apply {
            action = Intent.ACTION_SEND
            type = recu.type
            recu.getStringExtra(Intent.EXTRA_SUBJECT)?.let { putExtra(Intent.EXTRA_SUBJECT, it) }
            if (flux != null) {
                putExtra(Intent.EXTRA_STREAM, flux)
                // La permission de lecture accordée à cette activité ne suit pas d'elle-même :
                // sans la transmettre, l'écran principal ne pourrait pas ouvrir le fichier.
                clipData = android.content.ClipData.newRawUri(null, flux)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            } else {
                putExtra(Intent.EXTRA_TEXT, recu.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString())
            }
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        }
        startActivity(suite)
    }

    /** Une note choisie dans la liste : ouverte, ou d'abord déverrouillée. */
    internal fun choisir(recu: Recu, note: Item) {
        if (enCours) return
        if (app.access.isLocked(note)) {
            erreurMotDePasse = null
            aDeverrouiller = note
        } else {
            demander(recu, note)
        }
    }

    /** L'élément qui porte le mot de passe : la note elle-même, ou le dossier protégé qui la contient. */
    private fun proprietaire(note: Item): Item? = app.repository.find(note.lockOwnerId)

    private fun nomDuCoffre(note: Item): String? =
        proprietaire(note)?.takeIf { it.id != note.id }?.title?.ifBlank { "Sans titre" }

    /**
     * Vérifie le mot de passe et ouvre le coffre pour ce seul partage.
     *
     * La dérivation de clé est volontairement lente (des centaines de milliers d'itérations) :
     * elle se fait hors du fil d'affichage, sinon l'écran se figerait une demi-seconde.
     */
    internal fun essayerMotDePasse(recu: Recu, note: Item, motDePasse: String) {
        val coffre = proprietaire(note) ?: return
        val verrou = coffre.lock ?: return
        if (verification) return
        verification = true
        lifecycleScope.launch {
            val cle = withContext(Dispatchers.Default) { Crypto.verify(verrou, motDePasse) }
            verification = false
            // Écran quitté pendant le calcul : ouvrir maintenant, c'est ouvrir pour personne.
            if (!lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)) return@launch
            if (cle == null) {
                erreurMotDePasse = "Mot de passe incorrect"
                return@launch
            }
            ouvrirPourCePartage(coffre.id, cle)
            aDeverrouiller = null
            demander(recu, note)
        }
    }

    private fun ouvrirPourCePartage(coffreId: String, cle: javax.crypto.SecretKey) {
        if (!app.access.hasKey(coffreId)) {
            app.access.open(coffreId, cle)
            ouvertIci = coffreId
        }
    }

    private fun empreintePossible(note: Item): Boolean =
        proprietaire(note)?.lock?.biometric != null && Biometrics.isAvailable(this)

    private fun essayerEmpreinte(recu: Recu, note: Item) {
        val coffre = proprietaire(note) ?: return
        val verrou = coffre.lock ?: return
        val enveloppe = verrou.biometric ?: return
        val chiffreur = runCatching { Crypto.biometricDecryptCipher(enveloppe) }.getOrElse {
            erreurMotDePasse = "Empreinte indisponible pour cette note : utilisez le mot de passe"
            return
        }
        Biometrics.authenticate(
            activity = this,
            title = "Déverrouiller",
            subtitle = coffre.title.ifBlank { "Sans titre" },
            cipher = chiffreur,
            onSuccess = { authentifie ->
                val octets = runCatching { Crypto.unwrapWithBiometricCipher(authentifie, enveloppe) }.getOrNull()
                val cle = octets?.let { Crypto.verifyKeyBytes(verrou, it) }
                if (cle == null) {
                    app.repository.updateItem(coffre.id) { it.copy(lock = it.lock?.copy(biometric = null)) }
                    erreurMotDePasse = "Empreinte refusée : utilisez le mot de passe"
                } else {
                    ouvrirPourCePartage(coffre.id, cle)
                    aDeverrouiller = null
                    demander(recu, note)
                }
            },
            onError = { message -> erreurMotDePasse = message }
        )
    }

    /** Referme le coffre ouvert pour ce partage — l'écriture en attente part avant la clé. */
    private fun refermer() {
        val coffre = ouvertIci ?: return
        ouvertIci = null
        app.access.close(coffre)
    }

    /**
     * Quitter l'écran sans répondre (Accueil, écran éteint) referme aussi : `onDestroy` peut ne
     * venir que des heures plus tard, et le coffre resterait ouvert dans 36Note et sur le bureau.
     * Un ajout en cours, lui, referme après avoir écrit.
     */
    override fun onStop() {
        super.onStop()
        if (isChangingConfigurations || enCours || ouvertIci == null) return
        question = null
        refermer()
    }

    override fun onDestroy() {
        refermer()
        super.onDestroy()
    }

    /**
     * Pour un lien, pose la question de l'aperçu **à chaque partage**, une fois la note choisie —
     * y compris depuis une cible de partage directe, qui saute la liste des notes.
     *
     * Une case à cocher au-dessus de la liste passait inaperçue, et n'existait pas du tout pour
     * les cibles directes. Désactiver l'aperçu dans les réglages supprime la question : ni
     * aperçu, ni connexion.
     */
    internal fun demander(recu: Recu, cible: Item?) {
        if (enCours) return
        if (recu.url != null && recu.image == null && app.settings.apercuLiens.value) {
            question = Question(cible)
        } else {
            deposer(recu, cible, apercu = false)
        }
    }

    /**
     * Ajoute le contenu à [cible], ou à une note neuve si elle est `null`.
     *
     * L'écriture elle-même est protégée de l'annulation : quitter l'écran pendant qu'elle a lieu
     * ne doit pas laisser une image enregistrée sans note qui la référence.
     */
    internal fun deposer(recu: Recu, cible: Item?, apercu: Boolean) {
        if (enCours) return
        enCours = true
        apercuDemande = apercu
        lifecycleScope.launch {
            val url = recu.url
            var image: ImageRef? = null
            var titreApercu: String? = null

            if (recu.image != null) {
                image = withContext(Dispatchers.IO) { ImageStore.enregistrer(applicationContext, recu.image) }
                if (image == null) {
                    enCours = false
                    // Écran déjà quitté : `onStop` comptait sur la fin de cet ajout pour refermer.
                    if (!lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)) refermer()
                    Toast.makeText(this@PartageActivity, "Image illisible", Toast.LENGTH_LONG).show()
                    return@launch
                }
            } else if (url != null && apercu) {
                val trouve = ApercuLien.recuperer(url)
                titreApercu = trouve?.titre
                val octets = trouve?.image?.let { ApercuLien.telechargerImage(it) }
                image = octets?.let { withContext(Dispatchers.IO) { ImageStore.enregistrerOctets(applicationContext, it) } }
            }

            val contenu = if (recu.image != null) {
                // Une image partagée : son éventuel texte d'accompagnement suit l'image, sans légende.
                Partage.Contenu(null, recu.texte.orEmpty())
            } else {
                val brut = Partage.contenuDuTexte(recu.texte, recu.sujet)
                // Un titre trouvé sur la page vaut mieux que « youtu.be ».
                if (recu.sujet == null && titreApercu != null) brut.copy(titre = titreApercu) else brut
            }

            val texte = Partage.texteAPoser(contenu, url)

            val resultat = withContext(NonCancellable + Dispatchers.Default) {
                if (cible != null) ajouter(cible.id, image, texte)
                else creer(contenu.titre ?: recu.sujet, url, Partage.poser(emptyList(), image, texte))
            }

            // Le contenu est écrit (et chiffré) : le coffre ouvert pour l'occasion se referme.
            refermer()

            if (resultat == null) {
                image?.let { ImageStore.effacer(applicationContext, listOf(it.id)) }
                enCours = false
                Toast.makeText(
                    this@PartageActivity,
                    "Impossible d'ajouter : la note a été supprimée ou verrouillée",
                    Toast.LENGTH_LONG
                ).show()
                return@launch
            }

            RaccourcisPartage.publier(applicationContext, resultat)
            Toast.makeText(
                this@PartageActivity,
                "Ajouté à « ${resultat.title.ifBlank { "Sans titre" }} »",
                Toast.LENGTH_SHORT
            ).show()
            finish()
        }
    }

    /** Pose les blocs à la suite de la note. `null` si elle n'est plus accessible. */
    private fun ajouter(noteId: String, image: ImageRef?, texte: String): Item? {
        val repo = app.repository
        val access = app.access
        // Relue au dernier moment : le contenu a pu changer pendant la récupération de l'aperçu.
        val note = repo.find(noteId)?.takeIf { it.isNote && !access.isLocked(it) } ?: return null
        val existants = access.blocksOf(note) ?: return null
        // `stageBlocks` écrit tout de suite une note en clair ; une note protégée (ouverte) garde
        // son chiffrement en attente, qu'on force ici : l'écran se ferme juste après.
        access.stageBlocks(noteId, Partage.poser(existants, image, texte))
        access.flushPendingEncrypt()
        repo.flush()
        return repo.find(noteId)
    }

    /** Crée une note à la racine avec le contenu partagé. */
    private fun creer(titre: String?, url: String?, blocs: List<Block>): Item {
        val maintenant = System.currentTimeMillis()
        val note = Item(
            type = ItemType.NOTE,
            title = titre?.lines()?.firstOrNull()?.trim()?.debut(120)?.takeIf { it.isNotBlank() }
                ?: url?.let { Partage.hote(it) }
                ?: "Note partagée",
            createdAt = maintenant,
            updatedAt = maintenant,
            blocks = blocs,
            imageIds = com.note36.app.data.idsDesImages(blocs)
        )
        app.repository.upsert(note)
        app.repository.flush()
        return note
    }

    /** Chemin lisible du dossier qui contient la note, pour distinguer deux titres identiques. */
    private fun chemin(item: Item): String {
        val morceaux = mutableListOf<String>()
        var parent = app.repository.find(item.parentId)
        val vus = mutableSetOf<String>()
        while (parent != null && vus.add(parent.id)) {
            morceaux.add(0, parent.title.ifBlank { "Sans titre" })
            parent = app.repository.find(parent.parentId)
        }
        return morceaux.joinToString(" / ")
    }

    @OptIn(ExperimentalMaterial3Api::class)
    @Composable
    private fun ChoixDeLaNote(
        recu: Recu,
        notes: List<Item>,
        apercuDemande: Boolean,
        enCours: Boolean,
        verrouillee: (Item) -> Boolean,
        cheminDe: (Item) -> String,
        onChoisir: (Item) -> Unit,
        onNouvelle: () -> Unit,
        onFermer: () -> Unit
    ) {
        var recherche by remember { mutableStateOf("") }
        val visibles = remember(notes, recherche) {
            notes.filter { it.isNote }
                .filter { recherche.isBlank() || it.title.contains(recherche, ignoreCase = true) }
                .sortedWith(compareByDescending<Item> { it.pinned }.thenByDescending { it.lastActivity })
        }

        Scaffold(
            topBar = {
                TopAppBar(
                    title = { Text("Ajouter à une note") },
                    navigationIcon = {
                        IconButton(onClick = onFermer) { Icon(Icons.Default.Close, contentDescription = "Annuler") }
                    }
                )
            }
        ) { marges ->
            Box(modifier = Modifier.fillMaxSize().padding(marges)) {
                Column(modifier = Modifier.fillMaxSize().padding(horizontal = 16.dp)) {
                    // Ce qui va être ajouté : on doit le reconnaître avant de choisir.
                    Surface(
                        color = MaterialTheme.colorScheme.surfaceVariant,
                        shape = RoundedCornerShape(12.dp),
                        modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp)
                    ) {
                        Column(modifier = Modifier.padding(12.dp)) {
                            if (recu.image != null) {
                                Text("🖼 Image", style = MaterialTheme.typography.labelLarge)
                            }
                            val resume = listOfNotNull(recu.sujet, recu.texte).distinct().joinToString("\n")
                            if (resume.isNotBlank()) {
                                Text(
                                    resume,
                                    style = MaterialTheme.typography.bodyMedium,
                                    maxLines = 4,
                                    overflow = TextOverflow.Ellipsis
                                )
                            }
                        }
                    }

                    OutlinedTextField(
                        value = recherche,
                        onValueChange = { recherche = it },
                        label = { Text("Rechercher une note") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp)
                    )

                    LazyColumn(modifier = Modifier.weight(1f)) {
                        item(key = "nouvelle") {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(12.dp),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clickable(enabled = !enCours, onClick = onNouvelle)
                                    .padding(vertical = 14.dp)
                            ) {
                                Icon(Icons.Default.Add, contentDescription = null, tint = MaterialTheme.colorScheme.primary)
                                Text(
                                    "Nouvelle note",
                                    style = MaterialTheme.typography.bodyLarge,
                                    color = MaterialTheme.colorScheme.primary
                                )
                            }
                            HorizontalDivider()
                        }

                        if (visibles.isEmpty() && recherche.isNotBlank()) {
                            item(key = "vide") {
                                Text(
                                    "Aucun titre ne correspond.",
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    modifier = Modifier.padding(vertical = 24.dp)
                                )
                            }
                        }

                        items(visibles, key = { it.id }) { note ->
                            val fermee = verrouillee(note)
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(12.dp),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clickable(enabled = !enCours) { onChoisir(note) }
                                    .padding(vertical = 12.dp)
                            ) {
                                Box(
                                    modifier = Modifier
                                        .size(width = 5.dp, height = 34.dp)
                                        .background(Palette.accent(note.colorIndex), RoundedCornerShape(3.dp))
                                )
                                Column(modifier = Modifier.weight(1f)) {
                                    val attenue = if (fermee) MaterialTheme.colorScheme.onSurfaceVariant
                                    else MaterialTheme.colorScheme.onSurface
                                    Text(
                                        note.title.ifBlank { "Sans titre" },
                                        style = MaterialTheme.typography.bodyLarge,
                                        color = attenue
                                    )
                                    val dossier = cheminDe(note)
                                    val detail = when {
                                        fermee -> listOf("Protégée — mot de passe demandé", dossier)
                                            .filter { it.isNotBlank() }.joinToString(" · ")
                                        else -> dossier
                                    }
                                    if (detail.isNotBlank()) {
                                        Text(
                                            detail,
                                            style = MaterialTheme.typography.bodySmall,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant
                                        )
                                    }
                                }
                                if (note.isProtected) {
                                    Text(if (fermee) "🔒" else "🔓", style = MaterialTheme.typography.bodyMedium)
                                }
                            }
                            HorizontalDivider()
                        }
                    }
                }

                if (enCours) {
                    Surface(
                        color = MaterialTheme.colorScheme.background.copy(alpha = 0.85f),
                        modifier = Modifier.fillMaxSize()
                    ) {
                        Column(
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.Center,
                            modifier = Modifier.fillMaxSize()
                        ) {
                            if (roueAnimee) CircularProgressIndicator()
                            Text(
                                if (apercuDemande) "Récupération de l'aperçu…"
                                else "Ajout en cours…",
                                style = MaterialTheme.typography.bodyMedium,
                                modifier = Modifier.padding(top = 16.dp)
                            )
                        }
                    }
                }
            }
        }
    }

    /** « Ajouter l'aperçu ? » — posée après le choix de la note, pour chaque lien partagé. */
    @Composable
    private fun QuestionApercu(onOui: () -> Unit, onNon: () -> Unit, onAnnuler: () -> Unit) {
        AlertDialog(
            onDismissRequest = onAnnuler,
            title = { Text("Ajouter l'aperçu du lien ?") },
            text = {
                Text(
                    "Oui : l'image de l'article ou la vignette de la vidéo est ajoutée au-dessus du " +
                        "lien. 36Note contacte pour cela le site du lien.\n\n" +
                        "Non : seuls le texte et le lien sont ajoutés, sans aucune connexion."
                )
            },
            confirmButton = { TextButton(onClick = onOui) { Text("Oui, avec l'aperçu") } },
            dismissButton = { TextButton(onClick = onNon) { Text("Non, texte et lien") } }
        )
    }

    /** Mot de passe (ou empreinte) d'une note protégée choisie comme destination. */
    @Composable
    private fun FenetreDeverrouillage(
        note: Item,
        nomDuCoffre: String?,
        erreur: String?,
        verification: Boolean,
        empreintePossible: Boolean,
        onMotDePasse: (String) -> Unit,
        onEmpreinte: () -> Unit,
        onAnnuler: () -> Unit
    ) {
        var motDePasse by remember(note.id) { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = onAnnuler,
            title = { Text("🔒 ${note.title.ifBlank { "Sans titre" }}") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(
                        if (nomDuCoffre != null) "Cette note est dans le dossier protégé « $nomDuCoffre ». Son mot de passe est nécessaire pour y ajouter le partage."
                        else "Cette note est protégée. Son mot de passe est nécessaire pour y ajouter le partage.",
                        style = MaterialTheme.typography.bodyMedium
                    )
                    OutlinedTextField(
                        value = motDePasse,
                        onValueChange = { motDePasse = it },
                        label = { Text("Mot de passe") },
                        singleLine = true,
                        enabled = !verification,
                        isError = erreur != null,
                        visualTransformation = PasswordVisualTransformation(),
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Done),
                        keyboardActions = KeyboardActions(onDone = { if (motDePasse.isNotEmpty()) onMotDePasse(motDePasse) }),
                        modifier = Modifier.fillMaxWidth()
                    )
                    if (erreur != null) {
                        Text(erreur, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
                    }
                    if (empreintePossible) {
                        TextButton(onClick = onEmpreinte, enabled = !verification) { Text("Utiliser l'empreinte") }
                    }
                    Text(
                        "La note est refermée aussitôt le contenu ajouté.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant
                    )
                }
            },
            confirmButton = {
                TextButton(
                    onClick = { onMotDePasse(motDePasse) },
                    enabled = motDePasse.isNotEmpty() && !verification
                ) { Text(if (verification) "Vérification…" else "Déverrouiller et ajouter") }
            },
            dismissButton = { TextButton(onClick = onAnnuler) { Text("Annuler") } }
        )
    }
}
