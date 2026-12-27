package app.musea.player.core

import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.security.GeneralSecurityException
import org.junit.Assert.*
import org.junit.Test

class SessionStoreTest {
    @Test fun isolatedAccountsSurviveIndependentSignOut() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val stores = List(3) { SessionStore(context,"musea.fixture.provider.$it") }
        try {
            stores.forEachIndexed { i, store -> store.save("sample-$i".toByteArray()) }
            stores[1].clear()
            assertNull(stores[1].read())
            assertEquals("sample-0", stores[0].read()?.decodeToString())
            assertEquals("sample-2", stores[2].read()?.decodeToString())
        } finally { stores.forEach { it.clear() } }
    }

    @Test fun encryptReopenReplaceRejectTamperingAndClear() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val alias = "musea.fixture.session"
        val store = SessionStore(context, alias)
        val file = File(context.noBackupFilesDir, alias)
        val sample = "SESSDATA=unit-test-only".toByteArray()
        try {
            store.save(sample)
            val first = file.readBytes()
            assertFalse(first.decodeToString().contains("SESSDATA"))
            assertArrayEquals(sample, SessionStore(context, alias).read())
            store.save(sample)
            val second = file.readBytes()
            assertFalse(first.contentEquals(second))
            second[second.lastIndex] = (second.last().toInt() xor 1).toByte()
            file.writeBytes(second)
            assertThrows(GeneralSecurityException::class.java) { store.read() }
            store.clear()
            assertNull(SessionStore(context, alias).read())
        } finally { store.clear() }
    }
}
