package app.musea.player.core

import androidx.core.content.FileProvider
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.*
import org.junit.Test
import java.io.File

class UpdatePackageTest {
    @Test fun onlyUpdateCacheIsSharedWithInstaller() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val authority = "${context.packageName}.updates"
        val provider = requireNotNull(context.packageManager.resolveContentProvider(authority, 0))
        assertFalse(provider.exported)
        assertTrue(provider.grantUriPermissions)
        val apk = File(context.cacheDir, "updates/test.apk")
        val uri = FileProvider.getUriForFile(context, authority, apk)
        assertEquals("content", uri.scheme)
        assertEquals("application/vnd.android.package-archive", context.contentResolver.getType(uri))
        assertThrows(IllegalArgumentException::class.java) {
            FileProvider.getUriForFile(context, authority, File(context.cacheDir, "other.apk"))
        }
    }
}
