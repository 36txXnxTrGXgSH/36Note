package com.note36.app.ui

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking

/** Pose un mot de passe et attend la fin du calcul, que l'application fait hors du fil d'affichage. */
fun NotesViewModel.poserMotDePasse(id: String, motDePasse: String) = attendre { setLock(id, motDePasse) }

/** Ouvre un coffre et attend la fin du calcul. */
fun NotesViewModel.ouvrirCoffre(id: String, motDePasse: String) = attendre { unlock(id, motDePasse) == true }

private fun NotesViewModel.attendre(action: suspend () -> Boolean): Boolean {
    val avant = computeDispatcher
    computeDispatcher = Dispatchers.Default
    return try { runBlocking { action() } } finally { computeDispatcher = avant }
}
