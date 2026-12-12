package app.musea.player.core

import android.content.Context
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
 * 播放库的调用落在一条线程上，搜索和账号单独串行（等价于桌面端独占 Library 的播放 Worker 线程）：
 * 这些调用同步阻塞、内含网络，既不能卡界面，也要保证单一写入口。
 */
object MuseaCore {
    data class Account(val name: String = "", val face: String = "")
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
    private lateinit var sessions: SessionStore
    val account = MutableStateFlow(Account())
    val accountNotice = MutableStateFlow("")

    fun init(context: Context) {
        dataDir = File(context.filesDir, "data").absolutePath
        sessions = SessionStore(context)
        CoroutineScope(network).launch {
            try {
                val saved = sessions.read() ?: return@launch
                try {
                    search {
                        lastCaptions = null
                        account.value = Account(it.restoreSession(saved), it.accountFace())
                    }
                } finally { saved.fill(0) }
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                accountNotice.value = "上次登录未恢复，请检查网络或重新扫码"
            }
        }
    }

    suspend fun confirmLogin(attempt: Long) = search { client ->
        val name = client.commitLogin(attempt)
        accountNotice.value = try {
            val saved = client.sessionBytes()
            try { sessions.save(saved) } finally { saved.fill(0) }
            ""
        } catch (_: Exception) {
            sessions.clear()
            "未能保存登录状态，仅本次运行有效"
        }
        lastCaptions = null
        account.value = Account(name, client.accountFace())
    }

    suspend fun signOut() = search { client ->
        sessions.clear()
        client.signOut()
        lastCaptions = null
        account.value = Account()
        accountNotice.value = ""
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
