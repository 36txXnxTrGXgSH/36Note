# Règles ProGuard / R8 pour 36Note.
# La minification est active en release : elle réduit l'application et rend le code
# nettement moins lisible pour qui inspecterait l'APK.

# ---------------------------------------------------------------- kotlinx.serialization
# Les sérialiseurs sont générés à la compilation et retrouvés par réflexion :
# sans ces règles, R8 les supprime et la lecture du fichier de notes échoue.
-keepattributes *Annotation*, InnerClasses, RuntimeVisibleAnnotations
-dontnote kotlinx.serialization.**

-keepclassmembers class kotlinx.serialization.json.** {
    *** Companion;
}
-keepclasseswithmembers class kotlinx.serialization.json.** {
    kotlinx.serialization.KSerializer serializer(...);
}

# Modèles de 36Note (Item, Block, TableData, LockInfo, Note36Document…)
-keep,includedescriptorclasses class com.note36.app.data.**$$serializer { *; }
-keepclassmembers class com.note36.app.data.** {
    *** Companion;
}
-keepclasseswithmembers class com.note36.app.data.** {
    kotlinx.serialization.KSerializer serializer(...);
}

# ---------------------------------------------------------------- divers
# Les noms des énumérations circulent dans les préférences et le format .36note.
-keepclassmembers enum * {
    public static **[] values();
    public static ** valueOf(java.lang.String);
}
