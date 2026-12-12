package app.musea.player.core

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import java.io.File
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** Only accessed on MuseaCore's serialized account dispatcher. */
internal class SessionStore(context: Context, private val alias: String = "musea.bili.v1") {
    private val file = AtomicFile(File(context.noBackupFilesDir, alias))
    private val store by lazy { KeyStore.getInstance("AndroidKeyStore").apply { load(null) } }

    fun read(): ByteArray? {
        if (!file.baseFile.exists()) return null
        val key = store.getKey(alias, null) as? SecretKey ?: return null
        val data = file.readFully()
        require(data.size > 12 + 16)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, data, 0, 12))
        return cipher.doFinal(data, 12, data.size - 12)
    }

    fun save(value: ByteArray) {
        val key = store.getKey(alias, null) as? SecretKey ?: run {
            val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
            generator.init(KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256).build())
            generator.generateKey()
        }
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, key)
        check(cipher.iv.size == 12)
        val encrypted = cipher.iv + cipher.doFinal(value)
        val output = file.startWrite()
        try {
            output.write(encrypted)
            file.finishWrite(output)
        } catch (e: Exception) {
            file.failWrite(output)
            throw e
        }
    }

    fun clear() {
        file.delete()
        store.deleteEntry(alias)
    }
}
