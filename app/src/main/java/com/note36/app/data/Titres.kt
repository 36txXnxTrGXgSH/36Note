package com.note36.app.data

/** Longueur d'un titre, la même que sur le PC : plus long, la synchronisation ne pourrait plus le réécrire. */
const val TITRE_MAX = 200

/** Les [max] premières unités au plus, sans couper un émoji en deux. */
fun String.debut(max: Int): String {
    val coupe = take(max)
    return if (coupe.length < length && coupe.last().isHighSurrogate()) coupe.dropLast(1) else coupe
}

/** Titre tapé, collé ou importé : sur une seule ligne, sans dépasser [TITRE_MAX]. */
fun titreBorne(brut: String): String =
    brut.map { if (it < ' ' && it != '\t') ' ' else it }.joinToString("").debut(TITRE_MAX)
