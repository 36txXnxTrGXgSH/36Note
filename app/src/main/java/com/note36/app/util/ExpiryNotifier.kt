package com.note36.app.util

import android.app.AlarmManager
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import com.note36.app.MainActivity
import com.note36.app.Note36App
import com.note36.app.R
import com.note36.app.data.Item
import com.note36.app.data.NotesRepository
import com.note36.app.data.Settings
import java.util.concurrent.TimeUnit

/**
 * Prévient une heure avant la disparition d'une note temporaire.
 *
 * Les rappels sont programmés avec l'AlarmManager du système : ils survivent à la fermeture
 * de l'application. Aucun rappel n'est posé si la note a été créée pour une heure ou moins —
 * l'alerte arriverait en même temps que la note elle-même.
 */
object ExpiryNotifier {

    const val CHANNEL_ID = "note36_expiry"
    private const val EXTRA_TITLE = "note_title"
    private const val EXTRA_ID = "note_id"
    private val LEAD_TIME = TimeUnit.HOURS.toMillis(1)

    /** Un rappel peut sonner en avance de quelques minutes : Android regroupe les réveils. */
    private const val TOLERANCE = 15 * 60_000L

    fun ensureChannel(context: Context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val channel = NotificationChannel(
            CHANNEL_ID,
            "Notes temporaires",
            NotificationManager.IMPORTANCE_DEFAULT
        ).apply {
            description = "Rappel avant la disparition d'une note temporaire"
        }
        context.getSystemService(NotificationManager::class.java)?.createNotificationChannel(channel)
    }

    private fun alarmManager(context: Context): AlarmManager? =
        context.getSystemService(Context.ALARM_SERVICE) as? AlarmManager

    /** Une notification se lit écran verrouillé : le titre d'une note protégée n'y va pas. */
    private fun titreAnnonce(item: Item) = if (item.isProtected) "Note protégée" else item.title

    private fun pendingIntent(context: Context, item: Item): PendingIntent {
        val intent = Intent(context, ExpiryReceiver::class.java).apply {
            putExtra(EXTRA_TITLE, titreAnnonce(item))
            putExtra(EXTRA_ID, item.id)
        }
        return PendingIntent.getBroadcast(
            context,
            item.id.hashCode(),
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
    }

    /**
     * (Re)programme les rappels. On parcourt **tous** les éléments, pas seulement les
     * temporaires : une note redevenue permanente doit voir son rappel annulé.
     */
    fun reschedule(context: Context, items: List<Item>, enabled: Boolean) {
        val manager = alarmManager(context) ?: return
        val now = System.currentTimeMillis()

        items.forEach { item ->
            val expiry = item.expiresAt
            if (expiry == null) {
                runCatching { manager.cancel(pendingIntent(context, item)) }
                return@forEach
            }
            val fireAt = expiry - LEAD_TIME
            // Durée de vie totale : une note prévue pour une heure ou moins n'est pas annoncée.
            val lifetime = expiry - (if (item.createdAt > 0) item.createdAt else now)
            val worthNotifying = enabled && fireAt > now && lifetime > LEAD_TIME

            val intent = pendingIntent(context, item)
            if (worthNotifying) {
                runCatching {
                    manager.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, fireAt, intent)
                }
            } else {
                runCatching { manager.cancel(intent) }
            }
        }
    }

    fun cancel(context: Context, item: Item) {
        alarmManager(context)?.let { manager ->
            runCatching { manager.cancel(pendingIntent(context, item)) }
        }
        runCatching { NotificationManagerCompat.from(context).cancel(item.id.hashCode()) }
    }

    fun cancelAll(context: Context, items: List<Item>) {
        items.forEach { cancel(context, it) }
    }

    /**
     * Les alarmes du système sont perdues au redémarrage du téléphone :
     * on les repose dès que l'appareil a fini de démarrer.
     */
    class BootReceiver : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action != Intent.ACTION_BOOT_COMPLETED) return
            val pending = goAsync()
            val appContext = context.applicationContext
            Thread {
                runCatching {
                    if (Settings(appContext).notifyBeforeExpiry.value) {
                        // Lecture seule : le receveur ne doit rien écrire, son processus
                        // peut être arrêté dès qu'il a fini.
                        val items = NotesRepository.readItems(appContext)
                        ensureChannel(appContext)
                        reschedule(appContext, items, enabled = true)
                    }
                }
                pending.finish()
            }.start()
        }
    }

    /** Reçoit le rappel programmé et affiche la notification. */
    class ExpiryReceiver : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val id = intent.getStringExtra(EXTRA_ID).orEmpty()
            // La note a pu changer après la pose du rappel : supprimée ou prolongée depuis le PC,
            // protégée depuis.
            val note = (context.applicationContext as? Note36App)?.repository?.find(id)
            val expiry = note?.expiresAt ?: return
            if (expiry - System.currentTimeMillis() > LEAD_TIME + TOLERANCE) {
                reschedule(context, listOf(note), enabled = true)
                return
            }
            val title = titreAnnonce(note).ifBlank { "Note temporaire" }

            ensureChannel(context)

            val openApp = PendingIntent.getActivity(
                context,
                id.hashCode(),
                Intent(context, MainActivity::class.java),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            )

            val notification = NotificationCompat.Builder(context, CHANNEL_ID)
                .setSmallIcon(R.drawable.ic_stat_note)
                .setContentTitle("« $title » expire dans 1 heure")
                .setContentText("Ouvrez 36Note pour la conserver ou prolonger son délai.")
                .setAutoCancel(true)
                .setContentIntent(openApp)
                .setPriority(NotificationCompat.PRIORITY_DEFAULT)
                .build()

            try {
                NotificationManagerCompat.from(context).notify(id.hashCode(), notification)
            } catch (e: SecurityException) {
                // Notifications refusées dans les réglages d'Android : rien à annoncer.
            }
        }
    }
}
