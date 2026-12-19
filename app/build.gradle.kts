import java.util.Properties

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
}

/**
 * Clé de signature de release, décrite dans `keystore.properties` à la racine du projet.
 *
 * Ce fichier et le keystore restent hors du dépôt : sans eux, la compilation reste possible
 * et produit simplement un APK de release non signé.
 */
val keystoreProperties = Properties().apply {
    val file = rootProject.file("keystore.properties")
    if (file.exists()) file.inputStream().use { load(it) }
}

/**
 * Le keystore décrit par `keystore.properties` existe-t-il vraiment ?
 *
 * ⚠️ Tester la seule présence de la clé `storeFile` ne suffit pas, et c'est ce que faisait la
 * version précédente : le fichier de propriétés peut très bien rester en place alors que le `.jks`
 * qu'il désigne a été déplacé, renommé ou effacé. `assembleRelease` échouait alors sur
 * `validateSigningRelease` — « Keystore file not found » — au lieu de produire l'APK non signé
 * que le README promet. On vérifie donc le fichier lui-même.
 */
val keystoreFile: File? = keystoreProperties.getProperty("storeFile")
    // `rootProject.file` et non `file` : dans ce fichier, un chemin relatif se résoudrait sinon
    // depuis le module `app`, alors que `keystore.properties` vit à la racine du projet et
    // décrit un chemin relatif à cette racine. Un chemin absolu est rendu tel quel.
    ?.let { rootProject.file(it) }
    ?.takeIf { it.isFile }

android {
    namespace = "com.note36.app"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.note36.app"
        minSdk = 26
        targetSdk = 35
        versionCode = 28
        versionName = "1.26"
        vectorDrawables { useSupportLibrary = true }
    }

    signingConfigs {
        if (keystoreFile != null) {
            create("release") {
                storeFile = keystoreFile
                storePassword = keystoreProperties.getProperty("storePassword")
                keyAlias = keystoreProperties.getProperty("keyAlias")
                keyPassword = keystoreProperties.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        release {
            // Absente, la clé n'empêche pas de compiler : l'APK sort seulement non signé.
            signingConfig = signingConfigs.findByName("release")

            // R8 retire le code et les ressources inutilisés — la bibliothèque d'icônes
            // Material en représente l'essentiel — et rend l'APK bien moins lisible.
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    buildFeatures {
        compose = true
        // `BuildConfig.VERSION_CODE` sert à savoir quelle version annoncer au démarrage.
        // AGP 8 ne génère plus BuildConfig sans cette ligne.
        buildConfig = true
    }

    testOptions {
        unitTests {
            isIncludeAndroidResources = true
        }
    }

    packaging {
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1}"
        }
    }
}

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.lifecycle.runtime.ktx)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.activity.compose)

    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.ui)
    implementation(libs.androidx.ui.graphics)
    implementation(libs.androidx.ui.tooling.preview)
    implementation(libs.androidx.material3)
    implementation(libs.androidx.material.icons.extended)
    debugImplementation(libs.androidx.ui.tooling)

    implementation(libs.androidx.biometric)
    implementation(libs.androidx.fragment.ktx)
    implementation(libs.kotlinx.serialization.json)

    testImplementation(libs.junit)
    // Robolectric permet de dérouler le vrai parcours de l'application (ViewModel, stockage,
    // préférences) sans téléphone : les tests couvrent ainsi le code réellement exécuté.
    testImplementation(libs.robolectric)
    testImplementation(libs.androidx.test.core)
    testImplementation(libs.kotlinx.coroutines.test)
    // Composants Compose rendus pour de vrai dans les tests (tableau : les « + » d'insertion).
    testImplementation(platform(libs.androidx.compose.bom))
    testImplementation("androidx.compose.ui:ui-test-junit4")
}
