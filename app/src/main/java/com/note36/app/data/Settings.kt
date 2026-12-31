package com.note36.app.data

import android.annotation.SuppressLint
import android.content.Context
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

enum class ThemeMode { SYSTEM, LIGHT, DARK }

/** Ordre d'affichage des dossiers et des notes (les dossiers restent toujours en premier). */
enum class SortMode(val label: String) {
    RECENT("Récent d'abord"),
    OLDEST("Ancien d'abord"),
    NAME("Ordre alphabétique"),
    MANUAL("Mon classement")
}

/** Préférences simples de l'application (thème, options d'affichage). */
class Settings(context: Context) {

    private val prefs = context.applicationContext.getSharedPreferences("36note_prefs", Context.MODE_PRIVATE)

    private val _themeMode = MutableStateFlow(
        runCatching { ThemeMode.valueOf(prefs.getString(KEY_THEME, ThemeMode.SYSTEM.name)!!) }
            .getOrDefault(ThemeMode.SYSTEM)
    )
    val themeMode: StateFlow<ThemeMode> = _themeMode.asStateFlow()

    private val _dynamicColor = MutableStateFlow(prefs.getBoolean(KEY_DYNAMIC, false))
    val dynamicColor: StateFlow<Boolean> = _dynamicColor.asStateFlow()

    private val _gridView = MutableStateFlow(prefs.getBoolean(KEY_GRID, true))
    val gridView: StateFlow<Boolean> = _gridView.asStateFlow()

    private val _sortMode = MutableStateFlow(
        runCatching { SortMode.valueOf(prefs.getString(KEY_SORT, SortMode.RECENT.name)!!) }
            .getOrDefault(SortMode.RECENT)
    )
    val sortMode: StateFlow<SortMode> = _sortMode.asStateFlow()

    /** Clignotement lent des tuiles de notes temporaires. */
    private val _blinkTemporary = MutableStateFlow(prefs.getBoolean(KEY_BLINK, false))
    val blinkTemporary: StateFlow<Boolean> = _blinkTemporary.asStateFlow()

    /** Notification une heure avant la disparition d'une note temporaire. */
    private val _notifyBeforeExpiry = MutableStateFlow(prefs.getBoolean(KEY_NOTIFY_EXPIRY, false))
    val notifyBeforeExpiry: StateFlow<Boolean> = _notifyBeforeExpiry.asStateFlow()

    /** Quand c'est actif, tout élément protégé se referme dès qu'on le quitte. */
    private val _immediateRelock = MutableStateFlow(prefs.getBoolean(KEY_IMMEDIATE_RELOCK, false))
    val immediateRelock: StateFlow<Boolean> = _immediateRelock.asStateFlow()

    /**
     * Dernière version dont les nouveautés ont été affichées.
     *
     * Zéro signifie « jamais rien montré » : soit une première installation, soit une mise à
     * jour venue d'une version antérieure à cette fenêtre. `Changelog.aAnnoncer` distingue les
     * deux cas.
     */
    private val _derniereVersionVue = MutableStateFlow(prefs.getInt(KEY_VERSION_VUE, 0))
    val derniereVersionVue: StateFlow<Int> = _derniereVersionVue.asStateFlow()

    /**
     * Le navigateur d'un PC appairé peut-il modifier les notes, ou seulement les lire ?
     *
     * Actif par défaut — consulter sans pouvoir corriger une ligne n'a guère d'intérêt — mais
     * séparé de l'interrupteur du pont : ouvrir l'accès en lecture le temps de recopier quelque
     * chose ne devrait pas donner en même temps le droit de tout effacer.
     */
    /** Vue Word du téléphone : police à chasse fixe (Notepad) ou proportionnelle (Word). */
    private val _wordMono = MutableStateFlow(prefs.getBoolean(KEY_WORD_MONO, true))
    val wordMono: StateFlow<Boolean> = _wordMono.asStateFlow()

    fun setWordMono(actif: Boolean) {
        _wordMono.value = actif
        prefs.edit().putBoolean(KEY_WORD_MONO, actif).apply()
    }

    /** Vue Word du téléphone : page sombre (`true`), claire (`false`), ou comme l'application (`null`). */
    private val _wordNuit = MutableStateFlow(
        when (prefs.getString(KEY_WORD_NUIT, "")) { "1" -> true; "0" -> false; else -> null }
    )
    val wordNuit: StateFlow<Boolean?> = _wordNuit.asStateFlow()

    fun setWordNuit(nuit: Boolean?) {
        _wordNuit.value = nuit
        prefs.edit().putString(KEY_WORD_NUIT, when (nuit) { true -> "1"; false -> "0"; null -> "" }).apply()
    }

    private val _webEdit = MutableStateFlow(prefs.getBoolean(KEY_WEB_EDIT, true))
    val webEdit: StateFlow<Boolean> = _webEdit.asStateFlow()

    /**
     * Récupérer l'image et le titre d'un lien partagé depuis une autre application.
     *
     * Actif par défaut, puisque c'est ce que l'on attend d'un partage — mais c'est la seule
     * connexion sortante de 36Note : le site du lien apprend qu'on l'a consulté. L'interrupteur
     * est donc visible dans l'écran de partage lui-même, et retenu.
     */
    private val _apercuLiens = MutableStateFlow(prefs.getBoolean(KEY_APERCU_LIENS, true))
    val apercuLiens: StateFlow<Boolean> = _apercuLiens.asStateFlow()

    fun setThemeMode(mode: ThemeMode) {
        _themeMode.value = mode
        prefs.edit().putString(KEY_THEME, mode.name).apply()
    }

    fun setDynamicColor(enabled: Boolean) {
        _dynamicColor.value = enabled
        prefs.edit().putBoolean(KEY_DYNAMIC, enabled).apply()
    }

    fun setGridView(enabled: Boolean) {
        _gridView.value = enabled
        prefs.edit().putBoolean(KEY_GRID, enabled).apply()
    }

    fun setSortMode(mode: SortMode) {
        _sortMode.value = mode
        prefs.edit().putString(KEY_SORT, mode.name).apply()
    }

    fun setBlinkTemporary(enabled: Boolean) {
        _blinkTemporary.value = enabled
        prefs.edit().putBoolean(KEY_BLINK, enabled).apply()
    }

    fun setNotifyBeforeExpiry(enabled: Boolean) {
        _notifyBeforeExpiry.value = enabled
        prefs.edit().putBoolean(KEY_NOTIFY_EXPIRY, enabled).apply()
    }

    fun setDerniereVersionVue(code: Int) {
        _derniereVersionVue.value = code
        prefs.edit().putInt(KEY_VERSION_VUE, code).apply()
    }

    fun setWebEdit(enabled: Boolean) {
        _webEdit.value = enabled
        prefs.edit().putBoolean(KEY_WEB_EDIT, enabled).apply()
    }

    /**
     * Synchronisation avec 36Note pour Windows **par le Wi-Fi ou le Bluetooth** (décision D-004
     * du dépôt Windows). Désactivée par défaut : les adresses sous `/api/sync/` ne répondent alors
     * qu'au téléphone lui-même, c'est-à-dire au câble USB avec `adb forward`. La liaison n'étant
     * pas chiffrée, l'ouvrir au réseau fait circuler toutes les notes non protégées en clair.
     */
    private val _syncReseau = MutableStateFlow(prefs.getBoolean(KEY_SYNC_RESEAU, false))
    val syncReseau: StateFlow<Boolean> = _syncReseau.asStateFlow()

    fun setSyncReseau(enabled: Boolean) {
        _syncReseau.value = enabled
        prefs.edit().putBoolean(KEY_SYNC_RESEAU, enabled).apply()
    }

    /**
     * Identifiant stable de ce téléphone pour la synchronisation (tiré au hasard une fois, sans
     * lien avec le matériel) : le PC s'en sert pour reconnaître le téléphone d'une fois sur l'autre.
     */
    fun identifiantAppareil(): String = synchronized(this) {
        prefs.getString(KEY_APPAREIL, null) ?: java.util.UUID.randomUUID().toString().also {
            prefs.edit().putString(KEY_APPAREIL, it).apply()
        }
    }

    /**
     * Le PC verra un téléphone qu'il ne connaît pas : aucune note absente ici ne vaut alors
     * suppression chez lui, il la renvoie. Écrit tout de suite : au démarrage suivant, plus rien
     * ne dirait que les notes viennent de la copie de secours.
     */
    @SuppressLint("ApplySharedPref")
    fun oublierIdentifiantAppareil() = synchronized(this) {
        prefs.edit().remove(KEY_APPAREIL).commit()
        Unit
    }

    fun setApercuLiens(enabled: Boolean) {
        _apercuLiens.value = enabled
        prefs.edit().putBoolean(KEY_APERCU_LIENS, enabled).apply()
    }

    fun setImmediateRelock(enabled: Boolean) {
        _immediateRelock.value = enabled
        prefs.edit().putBoolean(KEY_IMMEDIATE_RELOCK, enabled).apply()
    }

    private companion object {
        const val KEY_THEME = "theme_mode"
        const val KEY_DYNAMIC = "dynamic_color"
        const val KEY_GRID = "grid_view"
        const val KEY_IMMEDIATE_RELOCK = "immediate_relock"
        const val KEY_SORT = "sort_mode"
        const val KEY_BLINK = "blink_temporary"
        const val KEY_NOTIFY_EXPIRY = "notify_before_expiry"
        const val KEY_WEB_EDIT = "web_edit"
        const val KEY_VERSION_VUE = "derniere_version_vue"
        const val KEY_APERCU_LIENS = "apercu_liens"
        const val KEY_WORD_MONO = "word_mono"
        const val KEY_WORD_NUIT = "word_nuit"
        const val KEY_SYNC_RESEAU = "sync_reseau"
        const val KEY_APPAREIL = "appareil_sync"
    }
}
