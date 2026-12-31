package com.note36.app.data

import javax.crypto.SecretKey

/**
 * Règle unique de cohérence des coffres (décision D-028 du dépôt Windows), appliquée par tout
 * chemin qui écrit des éléments venus de l'extérieur : la synchronisation avec le PC
 * (`SyncApi.appliquer`) et l'import d'une sauvegarde `.36note`.
 *
 * Elle se vérifie sur l'**état final**, sous le verrou d'écriture du dépôt, juste avant d'écrire :
 * 1. le porteur d'un élément est le plus proche ancêtre (ou lui-même) qui a un `lock` ;
 * 2. s'il y a un porteur : `lockOwnerId` = ce porteur, et le contenu d'une note est **chiffré**
 *    (`encrypted` présent, aucun bloc en clair) ;
 * 3. s'il n'y en a pas : ni `lockOwnerId`, ni contenu chiffré ;
 * 4. un `lock` retiré ou changé n'est admis que si tous les éléments qui le désignaient sont
 *    réécrits dans la même opération. Changé veut dire un autre mot de passe ([memeCle]) : un
 *    simple réglage du verrou laisse le contenu lisible.
 *
 * En cas d'écart : un élément en clair entré dans un coffre **ouvert** est chiffré avec la clé de
 * ce coffre ; coffre **fermé**, ou écart qu'aucun chiffrement ne répare : **refus de toute
 * l'opération**, rien n'est écrit.
 *
 * Contenu arrivé **déjà chiffré** (décision D-032) : coffre ouvert, il doit se déchiffrer avec la
 * clé de son porteur, sinon refus — il deviendrait illisible pour toujours. Coffre fermé, la
 * vérification est impossible : il est admis tel quel.
 *
 * Un coffre ouvert dont l'opération change le verrou compte comme fermé : sa clé est celle de
 * l'ancien mot de passe. Elle refuserait à tort un contenu bien rechiffré, et ce qu'elle
 * chiffrerait serait perdu.
 *
 * Seuls les éléments que l'opération touche sont examinés — écrits, sous un dossier écrit ou
 * supprimé (avant ou après), ou désignant un porteur écrit ou supprimé : un défaut ancien que rien
 * ne touche ne bloque pas toute synchronisation à venir.
 */
object Coffres {

    /** Même mot de passe : même sel et même jeton de contrôle, donc même clé. Le reste est un réglage. */
    fun memeCle(a: LockInfo?, b: LockInfo?): Boolean =
        a != null && b != null && a.salt == b.salt && a.check == b.check

    sealed interface Verdict

    /**
     * L'opération peut s'écrire : [elements] est l'état final à enregistrer, où les éléments
     * de [chiffres] viennent d'être chiffrés avec la clé de leur coffre ouvert.
     */
    data class Conforme(val elements: List<Item>, val chiffres: Set<String>) : Verdict

    /**
     * Toute l'opération est refusée. [ferme] : un coffre fermé devrait recevoir du contenu en
     * clair, l'ouvrir suffit ; sinon l'écart n'est pas réparable. [elements] : les éléments en
     * cause ; [porteurs] : les coffres concernés.
     */
    data class Refus(
        val ferme: Boolean,
        val raison: String,
        val elements: List<String>,
        val porteurs: Set<String>,
    ) : Verdict

    /**
     * @param final état complet après l'opération (ordre conservé dans le résultat).
     * @param ecrits éléments écrits par l'opération (ajoutés ou remplacés).
     * @param avant état complet avant l'opération, par identifiant.
     * @param retires éléments supprimés par l'opération.
     * @param cle clé d'un coffre ouvert pendant cette session, ou `null` s'il est fermé. Elle ne sert
     *   que si l'opération laisse son verrou.
     * @param chiffrer chiffre une liste de blocs avec une clé (celui de `NoteAccess`).
     * @param dechiffrable le contenu chiffré se déchiffre-t-il avec cette clé (AES-GCM authentifié) ?
     */
    fun verifier(
        final: List<Item>,
        ecrits: Set<String>,
        avant: Map<String, Item>,
        retires: Set<String> = emptySet(),
        cle: (String) -> SecretKey?,
        chiffrer: (SecretKey, List<Block>) -> String,
        dechiffrable: (SecretKey, String) -> Boolean = { cleCoffre, charge ->
            runCatching { Crypto.decrypt(cleCoffre, charge) }.isSuccess
        },
    ): Verdict {
        val parId = final.associateBy { it.id }
        val touches = ecrits + retires
        fun cleValable(porteur: String): SecretKey? =
            cle(porteur)?.takeIf { memeCle(avant[porteur]?.lock, parId[porteur]?.lock) }

        // Règle 4 : un verrou retiré ou changé laisserait indéchiffrable ce qui le désignait. Un
        // sous-dossier n'a rien de chiffré : le PC ne le renvoie pas pour un changement de mot de passe.
        for (id in touches) {
            val ancienVerrou = avant[id]?.lock ?: continue
            if (memeCle(parId[id]?.lock, ancienVerrou)) continue
            val oublies = avant.values
                .filter { it.lockOwnerId == id && it.id != id && it.id !in touches && it.encrypted != null }
                .map { it.id }
            if (oublies.isNotEmpty()) {
                return Refus(false, "Verrou retiré ou changé alors que des éléments le désignent encore", oublies, setOf(id))
            }
        }

        val aChiffrer = mutableListOf<Pair<Item, String>>()
        for (item in final) {
            val concerne = item.id in ecrits ||
                (item.lockOwnerId?.let { it in touches } == true) ||
                ancetres(item.id, parId).any { it.id in touches } ||
                ancetres(item.id, avant).any { it.id in touches }
            if (!concerne) continue

            val porteur = if (item.lock != null) item.id else ancetres(item.id, parId).firstOrNull { it.lock != null }?.id
            if (porteur == null) {
                // Règle 3 : un contenu chiffré sans porteur serait illisible pour toujours.
                if (item.lockOwnerId != null || item.encrypted != null) {
                    return Refus(false, "Élément protégé hors de tout dossier protégé", listOf(item.id), emptySet())
                }
                continue
            }
            val conforme = item.lockOwnerId == porteur && item.blocks.isEmpty() &&
                (item.isFolder || item.encrypted != null)
            if (conforme) {
                // D-032 : un contenu écrit déjà chiffré doit l'être avec la clé de son porteur.
                val charge = item.encrypted
                val cleOuverte = cleValable(porteur)
                if (item.id in ecrits && charge != null && cleOuverte != null && !dechiffrable(cleOuverte, charge)) {
                    return Refus(
                        false,
                        "Contenu chiffré illisible avec la clé du dossier protégé",
                        listOf(item.id),
                        setOf(porteur),
                    )
                }
                continue
            }
            // Règle 2 : seul du contenu en clair peut être mis en conformité, en le chiffrant.
            // Un contenu chiffré par un autre porteur, ou mêlé de blocs en clair, ne le peut pas.
            val enClair = item.encrypted == null && (item.isNote || item.blocks.isEmpty())
            if (!enClair) {
                return Refus(false, "Protection incohérente dans un dossier protégé", listOf(item.id), setOf(porteur))
            }
            aChiffrer += item to porteur
        }
        if (aChiffrer.isEmpty()) return Conforme(final, emptySet())

        val fermes = aChiffrer.filter { (_, porteur) -> cleValable(porteur) == null }
        if (fermes.isNotEmpty()) {
            return Refus(
                true,
                "Ouvrez d'abord le dossier protégé",
                fermes.map { it.first.id },
                fermes.map { it.second }.toSet(),
            )
        }
        val remplaces = aChiffrer.associate { (item, porteur) ->
            val protege = if (item.isNote) {
                item.copy(lockOwnerId = porteur, blocks = emptyList(), encrypted = chiffrer(cleValable(porteur)!!, item.blocks))
            } else {
                item.copy(lockOwnerId = porteur)
            }
            item.id to protege
        }
        return Conforme(final.map { remplaces[it.id] ?: it }, remplaces.keys)
    }

    /** Ancêtres de [id] dans [parId], du plus proche au plus lointain (arrêt sur un cycle). */
    private fun ancetres(id: String, parId: Map<String, Item>): List<Item> {
        val vus = mutableSetOf(id)
        val liste = mutableListOf<Item>()
        var courant = parId[id]?.parentId
        while (courant != null && vus.add(courant)) {
            val parent = parId[courant] ?: break
            liste += parent
            courant = parent.parentId
        }
        return liste
    }
}
