package com.note36.app.web

import android.app.Notification
import android.app.Service
import android.content.Intent
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import org.robolectric.shadow.api.Shadow
import org.robolectric.shadows.ShadowService

/**
 * Le service du pont face aux refus du système : Android 15 limite ces services à quelques heures
 * par jour, et tue l'application qui ne s'arrête pas quand il le demande.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class WebBridgeServiceTest {

    /** Android 12 et suivants : `ForegroundServiceStartNotAllowedException`, une `IllegalStateException`. */
    @Implements(Service::class)
    class ServiceRefuse : ShadowService() {
        @Implementation
        override fun startForeground(id: Int, notification: Notification?, type: Int) =
            throw IllegalStateException("temps épuisé")
    }

    @After
    fun tearDown() = WebBridge.arreter(androidx.test.core.app.ApplicationProvider.getApplicationContext())

    @Test
    fun `quand le systeme annonce la fin du temps accorde, le service s'arrete`() {
        val service = Robolectric.buildService(WebBridgeService::class.java).create().get()
        val prevenu = WebBridgeService::class.java.declaredMethods.firstOrNull { it.name == "onTimeout" && it.parameterCount == 2 }
        assertNotNull("Le service n'écoute pas onTimeout : le système tuerait l'application", prevenu)
        prevenu!!.invoke(service, 1, 1)
        assertTrue(shadowOf(service).isStoppedBySelf)
        assertFalse(WebBridge.estActif)
    }

    @Test
    @Config(sdk = [34], shadows = [ServiceRefuse::class])
    fun `demarrage refuse par le systeme, l'application continue et le reglage dit pourquoi`() {
        val service = Robolectric.buildService(WebBridgeService::class.java, Intent()).create()
        service.startCommand(0, 1)
        assertTrue(Shadow.extract<ShadowService>(service.get()).isStoppedBySelf)
        assertFalse(WebBridge.estActif)
        assertEquals("Android a refusé d'ouvrir le pont : réessayez plus tard", WebBridge.etat.value.erreur)
    }
}
