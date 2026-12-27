package app.musea.player.core

import android.content.Context
import coil3.SingletonImageLoader
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.supervisorScope
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.withContext
import musea.core.PlayerLibrary
import musea.core.VideoSearch
import java.io.File
import java.util.concurrent.Executors

/**
 * Rust core 的唯一入口。
 *
 * 播放库只有一个写线程，登录和 B 站私有 API 复用同一个账号客户端。
 * 目录请求独立执行，Rust 注册表共享有效会话。
 */
object MuseaCore {
    data class Account(val name: String = "", val face: String = "", val membership: String = "")
    private val executor = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, "musea-core").apply { isDaemon = true }
    }
    private val dispatcher = executor.asCoroutineDispatcher()
    private val network = Dispatchers.IO.limitedParallelism(1)
    private var search: VideoSearch? = null
    private data class CaptionEntry(val bvid: String, val cid: Long, val data: musea.core.Captions)
    private var lastCaptions: CaptionEntry? = null
    private var player: PlayerLibrary? = null
    private lateinit var dataDir: String
    private lateinit var sessions: Map<String, SessionStore>
    private val locks = listOf("bilibili", "qqmusic", "netease").associateWith { Mutex() }
    private val background = Dispatchers.IO.limitedParallelism(4)
    val profiles = MutableStateFlow<Map<String, Account>>(emptyMap())
    val scopes = MutableStateFlow<Map<String, String>>(emptyMap())
    val liked = MutableStateFlow<Set<String>>(emptySet())
    val active = MutableStateFlow<List<String>>(emptyList())
    val preferred = MutableStateFlow("")
    val account = MutableStateFlow(Account())
    val providers = MutableStateFlow<List<musea.core.ProviderStatus>>(emptyList())
    val playableOnly = MutableStateFlow(true)
    fun cacheScope(tag: String, filtered: Boolean) =
        if (tag.isBlank()) "" else "$tag:${if (filtered) "playable" else "all"}"

    val curatedMode = MutableStateFlow("light")
    val accountNotice = MutableStateFlow("")
    val restoring = MutableStateFlow(true)

    suspend fun syncSources() = library { lib ->
        lib.syncSources()
        providers.value = lib.providers()
        playableOnly.value = lib.playableOnly()
        curatedMode.value = lib.curatedMode()
        val available = providers.value.filter { it.active }.map { it.id }
        if (available != active.value) liked.value = lib.favorites().map { it.key }.toSet()
        active.value = available
        preferred.value = lib.preferredProvider().takeIf { it in active.value } ?: active.value.firstOrNull().orEmpty()
        account.value = profiles.value["bilibili"]?.takeIf { "bilibili" in active.value } ?: Account()
    }

    fun favoriteChanged(key: String, added: Boolean) {
        liked.update { if (added) it + key else it - key }
    }

    suspend fun clearCache(context: Context) = withContext(Dispatchers.IO) {
        sessions.keys.forEach { HomeCache.clear(it, includeMixed = true) }
        val images = SingletonImageLoader.get(context)
        images.memoryCache?.clear()
        images.diskCache?.clear()
        Settings.clearDiscovery()
    }

    suspend fun prefer(id: String) {
        library { it.setPreferredProvider(id) }
        syncSources()
    }

    fun init(context: Context) {
        dataDir = File(context.filesDir, "data").absolutePath
        HomeCache.init(context)
        sessions = locks.keys.associateWith { id ->
            SessionStore(context, if (id == "bilibili") "musea.bili.v1" else "musea.$id.v1")
        }
        CoroutineScope(SupervisorJob() + background).launch {
            try {
                syncSources()
                supervisorScope {
                    providers.value.filter { it.enabled }.forEach { source -> launch { restoreAccount(source.id) } }
                }
            } catch (e: Exception) {
                if (e is CancellationException) throw e
                accountNotice.value = "账号初始化失败"
            } finally { restoring.value = false }
        }
    }

    private fun profile(id: String, client: VideoSearch) {
        val row = client.accounts(id).first { it.provider == id }
        profiles.update { it + (id to Account(row.name, row.avatar, row.membership)) }
    }

    suspend fun restoreAccount(id: String) = withContext(background) {
        locks.getValue(id).withLock {
            try {
                syncSources()
                if (id in active.value || providers.value.none { it.id == id && it.enabled }) return@withLock
                val saved = sessions.getValue(id).read() ?: return@withLock
                try {
                    val tag = musea.core.savedCacheTag(id, saved)
                    if (tag.isBlank()) { accountNotice.value = "登录状态已过期，请重新扫码"; return@withLock }
                    scopes.update { it + (id to tag) }
                    val restore: (VideoSearch) -> Unit = { client ->
                        if (client.restoreProvider(id, saved)) profile(id, client)
                    }
                    if (id == "bilibili") search(restore) else VideoSearch().use(restore)
                } finally { saved.fill(0) }
            } catch (e: Exception) {
                if (e is CancellationException) throw e
                accountNotice.value = when (e) {
                    is musea.core.MuseaException -> "恢复登录失败：" + e.userText()
                    is java.security.GeneralSecurityException -> "系统密钥库无法解密上次的登录凭证"
                    else -> "读取上次登录状态失败"
                }
            } finally {
                syncSources()
                // 恢复期间允许预读缓存，验证失败后必须撤回该来源。
                if (id !in active.value) scopes.update { it - id }
            }
        }
    }

    suspend fun confirmLogin(attempt: Long, id: String) = withContext(NonCancellable) {
        locks.getValue(id).withLock {
            search { client ->
                if (id == "bilibili") client.commitLogin(attempt) else check(client.musicCommit(attempt) == id)
                profile(id, client)
                val saved = client.exportSession(id)
                try {
                    sessions.getValue(id).save(saved)
                    scopes.update { it + (id to musea.core.savedCacheTag(id, saved)) }
                    accountNotice.value = ""
                } catch (e: Exception) {
                    scopes.update { it - id }
                    val reason = when (e) {
                        is java.security.GeneralSecurityException -> "系统密钥库加密失败"
                        is java.io.IOException -> "写入本地凭证文件失败"
                        else -> "凭证保存失败"
                    }
                    accountNotice.value = "$reason，仅本次运行有效"
                } finally { saved.fill(0) }
                if (id == "bilibili") lastCaptions = null
            }
            syncSources()
        }
    }

    suspend fun signOut(id: String) = withContext(NonCancellable + background) {
        locks.getValue(id).withLock {
            sessions.getValue(id).clear()
            search { client ->
                if (id == "bilibili") { client.signOut(); lastCaptions = null } else client.musicLogout(id)
            }
            profiles.update { it - id }
            scopes.update { it - id }
            accountNotice.value = ""
            syncSources()
            HomeCache.clear(id, includeMixed = true)
            if (id == "bilibili") Settings.clearDiscovery()
        }
    }

    /** 独立只读请求，避免头像和 MV 查询阻塞扫码轮询。 */
    suspend fun <T> catalog(block: (VideoSearch) -> T): T = withContext(background) {
        try { VideoSearch().use(block) }
        catch (e: musea.core.MuseaException.LoginExpired) { syncSources(); throw e }
    }

    /** 把调用切到 core 线程执行。 */
    suspend fun <T> call(block: () -> T): T = withContext(dispatcher) { block() }

    /** 等播放库就绪后调用。block 里可以继续挂起（比如先查网络再下命令）。 */
    suspend fun <T> library(block: suspend (PlayerLibrary) -> T): T =
        withContext(dispatcher) { block(player ?: PlayerLibrary(dataDir).also { player = it }) }

    // Reopening the same part should not refetch subtitles during the transition.
    suspend fun captions(bvid: String, cid: Long): musea.core.Captions = search { client ->
        lastCaptions?.takeIf { it.bvid == bvid && it.cid == cid }?.data
            ?: client.captions(bvid, cid).also { lastCaptions = CaptionEntry(bvid, cid, it) }
    }

    suspend fun <T> search(block: (VideoSearch) -> T): T = withContext(network) {
        block(search ?: VideoSearch().also { search = it })
    }
}
