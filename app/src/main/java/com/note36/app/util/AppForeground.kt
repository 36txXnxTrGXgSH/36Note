package com.note36.app.util

/**
 * Distingue « l'utilisateur quitte 36Note » de « 36Note ouvre lui-même une autre application »
 * (sélecteur de fichiers, menu de partage, navigateur pour un lien).
 *
 * Sans cela, le reverrouillage automatique se déclencherait dès l'ouverture d'un sélecteur,
 * ce qui refermerait les dossiers protégés au mauvais moment.
 */
object AppForeground {

    @Volatile
    private var externalActivityExpected = false

    /**
     * À appeler **juste après** avoir lancé l'activité de l'autre application, jamais avant :
     * si le lancement échoue (aucune application capable d'ouvrir le lien, par exemple),
     * le drapeau resterait armé et ferait sauter le reverrouillage suivant.
     * Le lancement étant asynchrone, `onStop` arrive toujours après cet appel.
     */
    fun expectExternalActivity() {
        externalActivityExpected = true
    }

    /** Vrai une seule fois si une activité externe vient d'être lancée par l'application. */
    fun consumeExpectation(): Boolean {
        val expected = externalActivityExpected
        externalActivityExpected = false
        return expected
    }
}
