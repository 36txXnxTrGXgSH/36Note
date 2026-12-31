package com.note36.app.web

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import com.note36.app.MainActivity
import com.note36.app.Note36App
import com.note36.app.R
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * Le pont web tourne dans un service au premier plan, et c'est obligatoire.
 *
 * Un simple fil ne survivrait pas : dès que l'écran s'éteint, Android suspend le processus d'une
 * application au second plan, et la connexion du navigateur tomberait au bout de quelques
 * secondes. Le service au premier plan impose en retour une **notification permanente** — ce qui
 * est ici une qualité plutôt qu'une contrainte : tant que le pont est ouvert, on le voit.
 *
 * ## Extinction automatique
 * Trente minutes sans usage et le service s'arrête. Le cas visé est banal : on consulte ses notes
 * depuis le PC, on passe à autre chose — et le serveur resterait ouvert toute la nuit sur le
 * Wi-Fi. Un onglet oublié ne compte pas : sa page continue de sonder (elle doit savoir si une note
 * vient d'être reverrouillée), mais elle le dit, et le pont s'éteint quand même.
 *
 * ## Et les notes protégées se referment avec lui
 * Couper le pont reverrouille tout ce qui était ouvert. C'est le pendant de la règle inverse,
 * posée dans `MainActivity` : tant que le pont est ouvert, quitter l'application ne reverrouille
 * plus, sans quoi poser le téléphone suffirait à couper le PC de toute note protégée. Le pont
 * devient donc la durée de la session — visible dans la barre de notifications, et pas une
 * seconde de plus.
 */
class WebBridgeService : Service() {

    private var scope: CoroutineScope? = null
    private var veille: PowerManager.WakeLock? = null

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        // `intent` nul = le système nous recrée après nous avoir tués. Ce n'est PAS une demande
        // de l'utilisateur, et rouvrir un serveur sur le réseau sans que personne ne l'ait voulu
        // contredirait la promesse « il ne démarre jamais tout seul ».
        if (intent == null) {
            stopSelf()
            return START_NOT_STICKY
        }
        if (intent.action == ACTION_ARRETER) {
            arreter()
            return START_NOT_STICKY
        }

        // La notification EN PREMIER, avant toute chose susceptible d'échouer.
        // `startForegroundService` impose d'appeler `startForeground` dans les cinq secondes ; ne
        // pas le faire ne se solde pas par un service inerte mais par la **mort du processus** —
        // c'est-à-dire l'application entière, avec le chiffrement en attente qu'elle portait. Le
        // cas se produisait quand le port était déjà occupé.
        try {
            demarrerAuPremierPlan()
        } catch (e: IllegalStateException) {
            // `ForegroundServiceStartNotAllowedException` : le temps accordé par Android est épuisé.
            arreter("Android a refusé d'ouvrir le pont : réessayez plus tard")
            return START_NOT_STICKY
        }

        if (!WebBridge.demarrer(this)) {
            arreter(WebBridge.etat.value.erreur)
            return START_NOT_STICKY
        }

        prendreVeille()
        surveiller()
        // Pas de reprise automatique : voir la garde sur `intent` nul ci-dessus.
        return START_NOT_STICKY
    }

    /**
     * Android 15 accorde à ce type de service six heures par jour. Passé ce temps il prévient ici,
     * et tue l'application entière si le service ne s'arrête pas dans les secondes qui suivent.
     */
    override fun onTimeout(startId: Int, fgsType: Int) =
        arreter("Android limite le pont à six heures par jour : il vient de l'arrêter")

    private fun demarrerAuPremierPlan() {
        creerCanal(this)
        // Le même texte que les rafraîchissements ultérieurs : formulé autrement, la première
        // mise à jour aurait paru « différente » et réémis la notification pour rien.
        val texte = texteEtat()
        texteAffiche = texte
        val notification = construireNotification(this, texte)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            startForeground(ID_NOTIFICATION, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        } else {
            startForeground(ID_NOTIFICATION, notification)
        }
    }

    /**
     * Veille partielle : le processeur reste éveillé, l'écran non.
     *
     * Sans elle, une consultation depuis le PC alors que le téléphone est posé sur un meuble
     * s'interrompt dès la mise en veille profonde. `ON_AFTER_RELEASE` n'est pas utilisé : on ne
     * veut surtout pas rallumer l'écran.
     */
    private fun prendreVeille() {
        if (veille == null) {
            veille = try {
                getSystemService(PowerManager::class.java)
                    ?.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "36Note:pont-web")
                    // Sans cela, chaque `acquire` incrémenterait un compteur et le `release`
                    // final ne libérerait plus rien.
                    ?.apply { setReferenceCounted(false) }
            } catch (e: Exception) {
                null
            }
        }
        /*
         * Renouvelé à chaque tour de surveillance, avec une courte échéance.
         *
         * Prendre le verrou une seule fois pour plusieurs heures paraît plus simple et ne l'est
         * pas : passé le délai, Android le relâche, le champ reste non nul, et plus rien ne le
         * reprend — le pont devient intermittent sans que rien ne le signale. Une échéance
         * courte, sans cesse repoussée, corrige les deux bouts du problème : le verrou est repris
         * tant que le service tourne, et un service tué brutalement ne laisse jamais le téléphone
         * éveillé plus d'une minute et demie.
         */
        try {
            veille?.acquire(VEILLE_MS)
        } catch (e: Exception) {
        }
    }

    private fun surveiller() {
        if (scope != null) return
        val portee = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        scope = portee
        portee.launch {
            while (true) {
                delay(30_000)
                prendreVeille()
                WebBridge.publier(this@WebBridgeService, erreur = null)
                rafraichirNotification()
                if (WebBridge.inactiviteMs() > INACTIVITE_MAX_MS) {
                    arreter()
                    return@launch
                }
            }
        }
    }

    /** Dernier texte affiché : on ne réémet la notification que s'il a changé. */
    private var texteAffiche: String? = null

    private fun texteEtat(): String {
        val etat = WebBridge.etat.value
        val adresse = etat.url ?: return "En attente d'une adresse réseau"
        return when {
            !etat.actif -> "Arrêt en cours"
            etat.clients > 0 -> "$adresse — ${etat.clients} navigateur(s) connecté(s)"
            else -> "$adresse — en attente du code"
        }
    }

    /**
     * Rafraîchit la notification **seulement si son texte a changé**.
     *
     * Réémettre une notification identique toutes les trente secondes ne sert à rien et, sur un
     * canal audible, fait sonner le téléphone en boucle. Deux garde-fous plutôt qu'un : ce test,
     * et le canal silencieux — l'un évite le travail inutile, l'autre garantit le silence même
     * quand un rafraîchissement est légitime.
     */
    private fun rafraichirNotification() {
        val texte = texteEtat()
        if (texte == texteAffiche) return
        texteAffiche = texte
        try {
            NotificationManagerCompat.from(this).notify(ID_NOTIFICATION, construireNotification(this, texte))
        } catch (e: SecurityException) {
        }
    }

    private fun arreter(erreur: String? = null) {
        WebBridge.arreter(this, erreur)
        refermerLesCoffres()
        scope?.cancel()
        scope = null
        try {
            veille?.let { if (it.isHeld) it.release() }
        } catch (e: Exception) {
        }
        veille = null
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    /**
     * Reverrouille tout ce qui était ouvert.
     *
     * Pendant que le pont tourne, `MainActivity` ne reverrouille plus en quittant : c'est ici que
     * la contrepartie est payée. Le chiffrement en attente est écrit avant que les clés ne
     * disparaissent — `NoteAccess.closeAll` s'en charge.
     */
    private fun refermerLesCoffres() {
        runCatching { (applicationContext as Note36App).access.closeAll() }
    }

    override fun onDestroy() {
        // Le service peut être tué sans passer par `arreter` : le serveur doit fermer sa prise,
        // sinon le port reste occupé jusqu'à la mort du processus. La raison d'un arrêt reste affichée.
        WebBridge.arreter(this, WebBridge.etat.value.erreur)
        refermerLesCoffres()
        scope?.cancel()
        try {
            veille?.let { if (it.isHeld) it.release() }
        } catch (e: Exception) {
        }
        super.onDestroy()
    }

    companion object {
        const val ACTION_ARRETER = "com.note36.app.PONT_ARRETER"
        const val CHANNEL_PONT = "note36_pont_web"
        private const val ID_NOTIFICATION = 36_037
        private const val INACTIVITE_MAX_MS = 30 * 60 * 1000L

        /** Échéance du verrou de veille : trois tours de surveillance de marge. */
        private const val VEILLE_MS = 90_000L

        fun demarrer(context: Context) {
            val intent = Intent(context, WebBridgeService::class.java)
            context.startForegroundService(intent)
        }

        fun arreter(context: Context) {
            context.startService(
                Intent(context, WebBridgeService::class.java).setAction(ACTION_ARRETER)
            )
        }

        /** Canal discret : la notification informe, elle ne doit jamais sonner. */
        fun creerCanal(context: Context) {
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
            val canal = NotificationChannel(
                CHANNEL_PONT,
                "Consultation depuis un PC",
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                description = "Affiche l'adresse du pont tant qu'il est ouvert"
                setSound(null, null)
                enableVibration(false)
            }
            context.getSystemService(NotificationManager::class.java)?.createNotificationChannel(canal)
        }

        private fun construireNotification(context: Context, texte: String): Notification {
            val ouvrir = PendingIntent.getActivity(
                context, 0,
                Intent(context, MainActivity::class.java),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            )
            val couper = PendingIntent.getService(
                context, 1,
                Intent(context, WebBridgeService::class.java).setAction(ACTION_ARRETER),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            )
            return NotificationCompat.Builder(context, CHANNEL_PONT)
                .setSmallIcon(R.drawable.ic_stat_note)
                .setContentTitle("Consultation depuis un PC — ouverte")
                .setContentText(texte)
                .setStyle(NotificationCompat.BigTextStyle().bigText(texte))
                .setOngoing(true)
                .setContentIntent(ouvrir)
                .addAction(android.R.drawable.ic_menu_close_clear_cancel, "Couper", couper)
                .setPriority(NotificationCompat.PRIORITY_LOW)
                // Ceinture et bretelles pour les appareils qui réalertent malgré un canal discret.
                .setOnlyAlertOnce(true)
                .setSilent(true)
                .setDefaults(0)
                .setSound(null)
                .setVibrate(null)
                .setCategory(NotificationCompat.CATEGORY_SERVICE)
                .build()
        }
    }
}
