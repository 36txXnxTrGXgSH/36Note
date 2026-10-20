package com.note36.app.util

import java.util.Calendar
import java.util.concurrent.TimeUnit

/** Calcul et affichage des durées de vie des notes temporaires. */
object Expiry {

    enum class Span(val label: String) { HOURS("heures"), DAYS("jours"), MONTHS("mois") }

    fun computeExpiry(amount: Int, span: Span, from: Long = System.currentTimeMillis()): Long {
        val calendar = Calendar.getInstance().apply { timeInMillis = from }
        when (span) {
            Span.HOURS -> calendar.add(Calendar.HOUR_OF_DAY, amount)
            Span.DAYS -> calendar.add(Calendar.DAY_OF_MONTH, amount)
            Span.MONTHS -> calendar.add(Calendar.MONTH, amount)
        }
        return calendar.timeInMillis
    }

    /** Texte court du temps restant, ex. « 3 j 4 h ». */
    fun remainingLabel(expiresAt: Long, now: Long = System.currentTimeMillis()): String {
        val remaining = expiresAt - now
        if (remaining <= 0) return "expirée"
        val days = TimeUnit.MILLISECONDS.toDays(remaining)
        val hours = TimeUnit.MILLISECONDS.toHours(remaining) % 24
        val minutes = TimeUnit.MILLISECONDS.toMinutes(remaining) % 60
        return when {
            days >= 30 -> "${days / 30} mois"
            days >= 1 -> "$days j $hours h"
            hours >= 1 -> "$hours h $minutes min"
            else -> "$minutes min"
        }
    }
}
