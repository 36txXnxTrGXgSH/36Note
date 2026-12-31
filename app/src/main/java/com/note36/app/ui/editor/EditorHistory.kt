package com.note36.app.ui.editor

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.note36.app.data.Block

/** État complet d'une note à un instant donné. */
data class EditorSnapshot(val title: String, val blocks: List<Block>)

/**
 * Historique des modifications d'une note : annuler / rétablir.
 *
 * Les frappes successives dans un même bloc sont regroupées pour qu'une annulation
 * remonte d'une phrase plutôt que d'une lettre.
 */
class EditorHistory(initial: EditorSnapshot) {

    private val states = mutableListOf(initial)
    private var index = 0
    private var lastRecordAt = 0L
    private var groupStartedAt = 0L
    private var lastTouchedBlock: String? = null

    var canUndo by mutableStateOf(false)
        private set
    var canRedo by mutableStateOf(false)
        private set

    private fun refresh() {
        canUndo = index > 0
        canRedo = index < states.lastIndex
    }

    /**
     * Enregistre un nouvel état. [now] et [touchedBlockId] permettent de fusionner
     * les modifications rapprochées portant sur le même bloc.
     */
    fun record(snapshot: EditorSnapshot, now: Long, touchedBlockId: String?) {
        val current = states[index]
        if (current == snapshot) return

        val mergeable = touchedBlockId != null &&
            touchedBlockId == lastTouchedBlock &&
            now - lastRecordAt < MERGE_WINDOW_MS &&
            // Un groupe de frappes est borné : sans cela, une longue saisie ininterrompue
            // ne formerait qu'une seule étape et une annulation effacerait tout le travail.
            now - groupStartedAt < MAX_GROUP_MS &&
            index > 0

        if (mergeable) {
            states[index] = snapshot
        } else {
            while (states.lastIndex > index) states.removeAt(states.lastIndex)
            states += snapshot
            index = states.lastIndex
            groupStartedAt = now
            if (states.size > MAX_STATES) {
                states.removeAt(0)
                index--
            }
        }

        lastRecordAt = now
        lastTouchedBlock = touchedBlockId
        refresh()
    }

    /**
     * La note vient de changer ailleurs (partage, page web, PC) : [snapshot] devient le point de
     * départ. Annuler plus loin effacerait ce qui vient d'arriver.
     */
    fun repartir(snapshot: EditorSnapshot) {
        states.clear()
        states += snapshot
        index = 0
        lastTouchedBlock = null
        refresh()
    }

    fun undo(): EditorSnapshot? {
        if (index <= 0) return null
        index--
        lastTouchedBlock = null
        refresh()
        return states[index]
    }

    fun redo(): EditorSnapshot? {
        if (index >= states.lastIndex) return null
        index++
        lastTouchedBlock = null
        refresh()
        return states[index]
    }

    private companion object {
        const val MERGE_WINDOW_MS = 1_200L

        /** Durée maximale d'un groupe de frappes fusionnées (une étape d'annulation). */
        const val MAX_GROUP_MS = 6_000L
        const val MAX_STATES = 120
    }
}
