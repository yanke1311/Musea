package app.musea.player.core

import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.security.GeneralSecurityException
import org.junit.Assert.*
import org.junit.Test

class SessionStoreTest {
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
