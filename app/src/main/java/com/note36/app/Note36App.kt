package com.note36.app

import android.app.Application
import com.note36.app.data.NoteAccess
import com.note36.app.data.NotesRepository
import com.note36.app.data.ReperesDuCache
import com.note36.app.data.Settings
import com.note36.app.partage.RaccourcisPartage
import com.note36.app.widget.WidgetUpdater
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.debounce
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.merge
import kotlinx.coroutines.launch

class Note36App : Application() {

    lateinit var repository: NotesRepository
        private set

    lateinit var settings: Settings
        private set

    /**
     * Clés ouvertes et contenu déchiffré.
     *
     * Porté par l'application, et non par le ViewModel, parce que le pont web sert des requêtes
     * depuis un service : deux magasins de clés donneraient deux caches en clair désaccordés.
     */
    lateinit var access: NoteAccess
        private set

    /**
     * L'application vient-elle d'être installée pour la première fois ?
     *
     * ⚠️ Ce n'est pas la même chose que « aucune version n'a encore été vue ». Quelqu'un qui
     * passe de la 1.5 à la 1.6 n'a lui non plus jamais rien vu — et lui doit voir les
     * nouveautés. Le système distingue les deux : à la première installation, la date de
     * première installation et celle de dernière mise à jour sont identiques.
     *
     * En cas d'échec de l'interrogation, on répond `false` : mieux vaut annoncer des
     * nouveautés à quelqu'un qui découvre l'application que de les cacher à qui vient de
     * mettre à jour.
     */
    val premiereInstallation: Boolean by lazy {
        runCatching {
            val info = packageManager.getPackageInfo(packageName, 0)
            info.firstInstallTime == info.lastUpdateTime
        }.getOrDefault(false)
    }

    /** Portée de vie de l'application : sert à tenir les widgets à jour. */
    private val portee = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    override fun onCreate() {
        super.onCreate()
        ReperesDuCache.oublierLesPerimes(dataDir)
        repository = NotesRepository(this)
        settings = Settings(this)
        // Notes reprises de la copie de secours, ou perdues : ce qui manque n'a pas été supprimé.
        if (repository.fichierIllisible) settings.oublierIdentifiantAppareil()
        access = NoteAccess(repository)
        suivreLesWidgets()
        suivreLesCiblesDePartage()
    }

    /**
     * Retire du menu de partage les notes supprimées, ou devenues protégées.
     *
     * Même raisonnement que pour les widgets : observer la liste une seule fois, ici, couvre la
     * suppression depuis le téléphone, depuis le PC, la purge des notes temporaires et la pose
     * d'un mot de passe — sans avoir à y penser dans chacun de ces chemins.
     */
    private fun suivreLesCiblesDePartage() {
        portee.launch {
            repository.items.debounce(500).collect { items ->
                val publiees = runCatching {
                    androidx.core.content.pm.ShortcutManagerCompat
                        .getDynamicShortcuts(this@Note36App)
                        .mapNotNull { RaccourcisPartage.noteDe(it.id) }
                }.getOrDefault(emptyList())
                if (publiees.isEmpty()) return@collect
                val parId = items.associateBy { it.id }
                val aRetirer = publiees.filter { id -> parId[id]?.let { it.isProtected || !it.isNote } ?: true }
                RaccourcisPartage.retirer(this@Note36App, aRetirer)
            }
        }
    }

    /**
     * Ce qui rend les widgets « temps réel ».
     *
     * Toute écriture d'une note finit dans `repository.items`, et tout verrouillage dans
     * `access.unlockedIdsFlow`. Observer ces deux flux **une seule fois, ici**, suffit à couvrir
     * les quatre chemins d'écriture : l'éditeur du téléphone, la fenêtre rapide du bureau, le pont
     * web depuis un PC, et la purge des notes temporaires. Brancher chacun d'eux sur les widgets
     * séparément aurait garanti d'en oublier un.
     *
     * Le second flux compte autant que le premier : reverrouiller un coffre doit **retirer** son
     * contenu du bureau à l'instant, pas au prochain changement de texte.
     *
     * La valeur initiale que tout `StateFlow` émet à l'abonnement est écartée pour les notes, mais
     * pas pour les verrous : si Android a tué 36Note coffre ouvert, le bureau garde le texte déjà
     * dessiné, et seul ce premier passage, tous coffres fermés, l'en retire. Le regroupement de
     * 150 ms évite de redessiner à chaque frappe pendant une saisie.
     */
    private fun suivreLesWidgets() {
        portee.launch {
            merge(repository.items.drop(1), access.unlockedIdsFlow)
                .debounce(150)
                .collect { WidgetUpdater.rafraichir(this@Note36App) }
        }
    }
}
