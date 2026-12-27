#include "rust/cxx.h"
#include "startup_cache.h"
#include "listening_letters.h"
#include "update_checker.h"
#include "video_preview.h"
#include "musea_bridge/lib.h"

#include <QAbstractListModel>
#include <QAudioOutput>
#include <QBuffer>
#include <QCoreApplication>
#include <QDeadlineTimer>
#include <QElapsedTimer>
#include <QDeadlineTimer>
#include <QDir>
#include <QTemporaryFile>
#include <QGuiApplication>
#include <QHash>
#include <QIcon>
#include <QImage>
#include <QList>
#include <QMediaPlayer>
#include <QMetaObject>
#include <QModelIndex>
#include <QObject>
#include <QQmlApplicationEngine>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QSet>
#include <QStandardPaths>
#include <QString>
#include <QSettings>
#include <QThread>
#include <QTimer>
#include <QUrl>
#include <QVariant>
#include <QVariantMap>
#include <QWindow>
#include <QtConcurrent/QtConcurrentRun>
#include <algorithm>
#include <functional>
#include <memory>
#include <optional>

#ifdef Q_OS_WIN
#include <qt_windows.h>
#include <shlobj.h>
#endif

#ifdef Q_OS_MACOS
void integrateMacTitleBar(QWindow& window);
#endif

QString qstr(const char* value) {
    return QString::fromUtf8(value ? value : "");
}
QString qstr(const rust::String& value) {
    return QString::fromUtf8(value.data(), static_cast<qsizetype>(value.size()));
}
QString qstr(const rust::Str& value) {
    return QString::fromUtf8(value.data(), static_cast<qsizetype>(value.size()));
}

/// 队列/收藏里的一首。`key` 是跨平台资源身份（provider:sourceId）；
/// `bvid`/`cid` 只在 B 站视频上有值，驱动选集、字幕、评论与预览这些 B 站专属功能。
struct Row {
    quint64 entryId = 0;
    QString provider;
    QString sourceId;
    QString key;
    QString bvid;
    QString cid;
    QString title;
    QString artist;
    QString cover;
};
Q_DECLARE_METATYPE(Row)
Q_DECLARE_METATYPE(QList<Row>)

struct PlayInfo {
    QString state;
    quint64 session = 0;
    quint64 entryId = 0;
    QString provider;
    QString sourceId;
    QString key;
    quint64 cid = 0;
    QString bvid;
    QString title;
    QString artist;
    QString cover;
    QString source;
    QString message;
    quint64 resumeMs = 0;
    quint64 firstCid = 0;
    bool hasNext = false;
    bool hasPrevious = false;
    /// 这次加载来自自动恢复：沿用用户的播放/暂停意图，并先停在断点。
    bool recovering = false;
    QDeadlineTimer recoveryDeadline;
};
Q_DECLARE_METATYPE(PlayInfo)

struct PlaylistRow {
    qint64 id = 0;
    QString name;
    quint64 count = 0;
};
Q_DECLARE_METATYPE(PlaylistRow)
Q_DECLARE_METATYPE(QList<PlaylistRow>)

/// 队列变更结果（完整快照 + 显式停止动作 + 导航能力），避免增量/快照/错误混用同一信号。
struct QueueResult {
    bool ok = false;
    QList<Row> rows;
    quint64 duplicateCount = 0;
    bool stop = false;
    bool clearCurrent = false;
    bool hasNext = false;
    bool hasPrevious = false;
    QString message;
};
Q_DECLARE_METATYPE(QueueResult)

namespace {

#ifdef Q_OS_WIN
// Qt 的标准目录会随进程完整性级别改变。固定使用当前用户的 Local，禁止静默切换库。
QString windowsConfigDir() {
    PWSTR path = nullptr;
    const auto status = SHGetKnownFolderPath(FOLDERID_LocalAppData, KF_FLAG_DONT_VERIFY | KF_FLAG_NO_PACKAGE_REDIRECTION,
                                              nullptr, &path);
    const auto root = SUCCEEDED(status) ? QString::fromWCharArray(path) : QString();
    CoTaskMemFree(path);
    return root.isEmpty() ? QString() : QDir(root).filePath(QStringLiteral("Musea"));
}

#endif

/// B 站资源 ID 形如 `BV 号:CID`；其余来源没有 BV 号与分 P。
void fillBiliIdentity(Row& row) {
    if (row.provider != QStringLiteral("bilibili")) return;
    const auto colon = row.sourceId.indexOf(u':');
    row.bvid = row.sourceId.left(colon);
    row.cid = colon < 0 ? QString() : row.sourceId.mid(colon + 1);
}

Row toRow(quint64 entryId, const musea::Track& track) {
    Row row;
    row.entryId = entryId;
    row.provider = qstr(track.provider);
    row.sourceId = qstr(track.source_id);
    row.key = row.provider + u':' + row.sourceId;
    row.title = qstr(track.title);
    row.artist = qstr(track.artist);
    row.cover = qstr(track.cover);
    fillBiliIdentity(row);
    return row;
}

QVariantMap toTrackMap(const musea::Track& track) {
    const auto row = toRow(0, track);
    return {{"provider", row.provider}, {"sourceId", row.sourceId}, {"key", row.key}, {"bvid", row.bvid},
            {"cid", row.cid}, {"title", row.title}, {"artist", row.artist}, {"cover", row.cover},
            {"album", qstr(track.album)}, {"durationMs", QVariant::fromValue<quint64>(track.duration_ms)}};
}

QList<Row> toRows(const rust::Vec<musea::QueueItem>& items) {
    QList<Row> rows;
    rows.reserve(static_cast<qsizetype>(items.size()));
    for (const auto& item : items) rows.append(toRow(item.entry_id, item.track));
    return rows;
}

QList<PlaylistRow> toPlaylistRows(const rust::Vec<musea::Playlist>& items) {
    QList<PlaylistRow> rows;
    rows.reserve(static_cast<qsizetype>(items.size()));
    for (const auto& item : items) {
        rows.append(PlaylistRow{item.id, qstr(item.name), item.count});
    }
    return rows;
}

PlayInfo toPlayInfo(const musea::Playback& p) {
    PlayInfo info;
    info.state = qstr(p.state);
    info.session = p.session;
    info.entryId = p.entry_id;
    info.provider = qstr(p.provider);
    info.sourceId = qstr(p.source_id);
    if (!info.provider.isEmpty()) info.key = info.provider + u':' + info.sourceId;
    info.bvid = qstr(p.bvid);
    info.cid = p.cid;
    info.title = qstr(p.title);
    info.artist = qstr(p.artist);
    info.cover = qstr(p.cover);
    info.source = qstr(p.source);
    info.message = qstr(p.message);
    info.resumeMs = p.resume_ms;
    info.firstCid = p.first_cid;
    info.hasNext = p.has_next;
    info.hasPrevious = p.has_previous;
    info.recovering = p.recovering;
    if (p.recovering) info.recoveryDeadline.setRemainingTime(p.recovery_remaining_ms, Qt::PreciseTimer);
    return info;
}

QueueResult toQueueResult(const musea::QueueSnapshot& s) {
    QueueResult r;
    r.ok = true;
    r.rows = toRows(s.queue);
    r.duplicateCount = s.duplicate_count;
    r.stop = s.stop;
    r.clearCurrent = s.clear_current;
    r.hasNext = s.has_next;
    r.hasPrevious = s.has_previous;
    return r;
}

/// 搜索/推荐结果。`id` 是平台内资源 ID；B 站视频的 `bvid` 与之相同，供选集、入队等 B 站专属操作使用。
/// `key` 是可收藏的资源键，所有来源按它判断身份。
QVariantList toVideoRows(const rust::Vec<musea::SearchItem>& items) {
    QVariantList rows;
    for (const auto& row : items) {
        const auto provider = qstr(row.provider);
        const auto id = qstr(row.id);
        rows.append(QVariantMap{{"id", id}, {"provider", provider}, {"kind", row.kind}, {"key", qstr(row.key)},
            {"bvid", provider == QStringLiteral("bilibili") ? id : QString()},
            {"title", qstr(row.title)}, {"author", qstr(row.author)}, {"cover", qstr(row.cover)},
            {"duration", qstr(row.duration)}, {"rank", row.rank}});
    }
    return rows;
}

QVariantList toProviderRows(const rust::Vec<musea::ProviderStatus>& items) {
    QVariantList rows;
    for (const auto& row : items) {
        QVariantList capabilities;
        for (const auto capability : row.capabilities) capabilities.append(capability);
        rows.append(QVariantMap{{"id", qstr(row.id)}, {"name", qstr(row.name)}, {"description", qstr(row.description)},
            {"enabled", row.enabled}, {"signedIn", row.signed_in}, {"active", row.active}, {"account", row.account},
            {"notice", qstr(row.notice)}, {"capabilities", capabilities}});
    }
    return rows;
}

QVariantList toArtistRows(const rust::Vec<musea::Artist>& artists) {
    QVariantList rows;
    for (const auto& artist : artists)
        rows.append(QVariantMap{{"name", qstr(artist.name)}, {"tag", qstr(artist.tag)}});
    return rows;
}

class SearchWorker final : public QObject {
    Q_OBJECT

public:
    explicit SearchWorker(std::shared_ptr<rust::Box<musea::DiscoverySession>> session) : discoverySession_(std::move(session)) {}

public slots:
    void search(quint64 request, const QString& keyword, quint32 page, const QString& scope) {
        const auto bytes = keyword.toUtf8();
        try {
            const auto result = api().search_provider(rust::Str(bytes.constData(), bytes.size()), page, rust::Str(scope.toStdString()));
            emit searchReady(request, toVideoRows(result.items), page, result.has_more, {});
        } catch (const rust::Error& e) {
            emit searchReady(request, {}, page, false, qstr(e.what()));
        }
    }

    void discoverArtists(quint64 generation, const QString& seed) {
        const auto bytes = seed.toUtf8();
        try {
            emit artistsReady(generation, toArtistRows(api().discover_artists(rust::Str(bytes.constData(), bytes.size()))), {});
        } catch (const rust::Error& e) {
            emit artistsReady(generation, {}, qstr(e.what()));
        }
    }
    void discover(quint64 request, const QString& seed) {
        const auto bytes = seed.toUtf8();
        try {
            emit discoveryReady(request, seed, toVideoRows(api().discover(rust::Str(bytes.constData(), bytes.size()))), {});
        } catch (const rust::Error& e) {
            emit discoveryReady(request, seed, {}, qstr(e.what()));
        }
    }

    void subtitles(quint64 request, const QString& key, const QString& bvid, quint64 cid) {
        try {
            const auto result = bvid.isEmpty()
                ? api().music_lyrics(rust::Str(key.toStdString()))
                : api().subtitles(rust::Str(bvid.toStdString()), cid);
            QVariantList rows;
            for (const auto& line : result.lines) {
                rows.append(QVariantMap{{"ms", QVariant::fromValue<quint64>(line.ms)},
                    {"endMs", QVariant::fromValue<quint64>(line.end_ms)}, {"text", qstr(line.text)},
                    {"translation", qstr(line.translation)}});
            }
            emit subtitlesReady(request, rows, qstr(result.status), qstr(result.language), result.needs_login);
        } catch (const rust::Error& e) {
            emit subtitlesReady(request, {}, qstr(e.what()), {}, false);
        }
    }

    void resolvePreview(quint64 request, const QString& bvid, quint64 cid) {
        try {
            const auto bytes = bvid.toUtf8();
            emit previewResolved(request, qstr(api().preview_source(rust::Str(bytes.constData(), bytes.size()), cid)), {});
        } catch (const rust::Error& e) { emit previewResolved(request, {}, qstr(e.what())); }
    }

    void musicLogin(const QString& id, quint64 attempt) {
        try {
            emit loginQrReady(attempt, qstr(api().music_login(rust::Str(id.toStdString()), attempt)), {});
        } catch (const rust::Error& e) { emit loginQrReady(attempt, {}, qstr(e.what())); }
    }
    void musicPoll(quint64 attempt) {
        try {
            const auto status = qstr(api().music_poll(attempt));
            if (status == QStringLiteral("retry")) {
                emit loginPollReady(attempt, QStringLiteral("waiting"), {});
            } else {
                emit loginPollReady(attempt, status, {});
            }
        }
        catch (const rust::Error& e) { emit loginPollReady(attempt, {}, qstr(e.what())); }
    }
    void publishMusicProfile(const QString& id) {
        for (const auto& row : api().accounts(rust::Str(""))) {
            if (qstr(row.provider) == id) emit musicProfile(id, qstr(row.name), qstr(row.avatar), qstr(row.membership));
        }
    }
    void restoreMusic(const QString& id) {
        try {
            if (!scannedCacheIds_.contains(id)) publishCacheTags();
            if (!api().music_restore(rust::Str(id.toStdString()))) return;
            publishMusicProfile(id);
            emit musicAccountChanged(0, id, {});
        } catch (const rust::Error& e) {
            publishCacheTags();
            emit musicAccountChanged(0, id, qstr(e.what()));
        }
    }
    void musicCommit(quint64 attempt) {
        try {
            const auto id = qstr(api().music_commit(attempt));
            publishCacheTags();
            publishMusicProfile(id);
            emit musicAccountChanged(attempt, id, {});
        }
        catch (const rust::Error& e) { emit musicAccountChanged(attempt, {}, qstr(e.what())); }
    }
    void musicLogout(const QString& id) {
        try {
            api().music_logout(rust::Str(id.toStdString()));
            publishCacheTags();
            emit musicProfile(id, {}, {}, {});
            emit musicAccountChanged(0, id, {});
        } catch (const rust::Error& e) { emit musicAccountChanged(0, id, qstr(e.what())); }
    }
    void browse(quint64 request, const QString& id, const QString& kind, const QString& key) {
        try {
            const auto rows = api().music_browse(rust::Str(id.toStdString()), rust::Str(kind.toStdString()), rust::Str(key.toStdString()));
            emit catalogReady(request, id, kind, toVideoRows(rows), {});
        } catch (const rust::Error& e) { emit catalogReady(request, id, kind, {}, qstr(e.what())); }
    }

    void generateLogin(quint64 attempt) {
        try {
            const auto qr = api().generate_login(attempt);
            const int size = static_cast<int>(qr.size);
            const int quietZone = 4;
            QImage image(size + quietZone * 2, size + quietZone * 2, QImage::Format_RGB32);
            image.fill(Qt::white);
            for (int y = 0; y < size; ++y) {
                for (int x = 0; x < size; ++x) {
                    if (qr.cells[static_cast<size_t>(y * size + x)]) image.setPixelColor(x + quietZone, y + quietZone, Qt::black);
                }
            }
            QByteArray png;
            QBuffer buffer(&png);
            if (!buffer.open(QIODevice::WriteOnly) || !image.save(&buffer, "PNG")) {
                emit loginQrReady(attempt, {}, QStringLiteral("无法显示扫码二维码"));
                return;
            }
            emit loginQrReady(attempt, QStringLiteral("data:image/png;base64,") + QString::fromLatin1(png.toBase64()), {});
        } catch (const rust::Error& e) { emit loginQrReady(attempt, {}, qstr(e.what())); }
    }

    void pollLogin(quint64 attempt) {
        try { emit loginPollReady(attempt, qstr(api().poll_login(attempt)), {}); }
        catch (const rust::Error& e) { emit loginPollReady(attempt, {}, qstr(e.what())); }
    }

    void commitLogin(quint64 attempt) {
        try {
            const auto result = api().commit_login(attempt);
            publishCacheTags();
            emit accountReady(attempt, qstr(result.name), {}, qstr(result.notice), qstr(result.face));
        } catch (const rust::Error& e) { emit accountReady(attempt, {}, qstr(e.what()), {}, {}); }
    }

    void restoreLogin() {
        try {
            publishCacheTags();
            const auto name = api().restore_login();
            emit accountReady(0, qstr(name), {}, {}, qstr(api().account_face()));
        }
        catch (const rust::Error& e) { emit accountReady(0, {}, qstr(e.what()), {}, {}); }
    }

    void cancelLogin(quint64 attempt) { if (search_) (*search_)->cancel_login(attempt); }

    void signOut() {
        try {
            if (search_) (*search_)->sign_out();
            publishCacheTags();
            emit accountReady(0, {}, {}, {}, {});
        } catch (const rust::Error& e) { emit accountReady(0, {}, qstr(e.what()), {}, {}); }
    }

    void comments(quint64 request, const QString& bvid, quint32 page, quint64 root) {
        try {
            const auto id = bvid.toUtf8();
            const auto result = api().comments(rust::Str(id.constData(), id.size()), page, root);
            QVariantList rows;
            for (const auto& item : result.items) {
                rows.append(QVariantMap{{"id", qstr(item.id)}, {"author", qstr(item.author)}, {"text", qstr(item.text)},
                    {"avatar", qstr(item.avatar)}, {"createdAt", QVariant::fromValue<quint64>(item.created_at)},
                    {"byUploader", item.by_uploader}, {"bodyMarkup", qstr(item.body_markup)},
                    {"replies", QVariant::fromValue<quint64>(item.replies)}, {"likes", QVariant::fromValue<quint64>(item.likes)}});
            }
            emit commentsReady(request, rows, result.total, result.next, {});
        } catch (const rust::Error& e) {
            emit commentsReady(request, {}, 0, 0, qstr(e.what()));
        }
    }

signals:
    void previewResolved(quint64 request, QString source, QString error);
    void subtitlesReady(quint64 request, QVariantList rows, QString status, QString language, bool needsLogin);
    void catalogReady(quint64 request, QString id, QString kind, QVariantList rows, QString error);
    void cacheTagsReady(QVariantMap tags);
    void musicProfile(QString id, QString name, QString avatar, QString membership);
    void musicAccountChanged(quint64 attempt, QString id, QString error);
    void loginQrReady(quint64 attempt, QString image, QString error);
    void loginPollReady(quint64 attempt, QString status, QString error);
    void accountReady(quint64 attempt, QString name, QString error, QString notice, QString face);
    void commentsReady(quint64 request, QVariantList rows, quint64 total, quint32 next, QString error);
    void discoveryReady(quint64 request, QString seed, QVariantList rows, QString error);
    void artistsReady(quint64 generation, QVariantList rows, QString error);
    void searchReady(quint64 request, QVariantList rows, quint32 page, bool hasMore, QString error);

private:
    QStringList scannedCacheIds_;
    void publishCacheTags() {
        QVariantMap tags;
        for (const char* id : {"bilibili", "qqmusic", "netease"}) {
            const auto tag = qstr(api().cache_tag(rust::Str(id)));
            if (!tag.isEmpty()) tags.insert(QString::fromLatin1(id), tag);
        }
        scannedCacheIds_ = tags.keys();
        emit cacheTagsReady(tags);
    }
    musea::VideoSearch& api() {
        if (!search_) {
            search_.emplace(musea::new_video_search());
            (*search_)->share_discovery_session(**discoverySession_);
        }
        return **search_;
    }
    std::shared_ptr<rust::Box<musea::DiscoverySession>> discoverySession_;
    std::optional<rust::Box<musea::VideoSearch>> search_;
};

/// 专用线程：串行调用 Rust。所有阻塞都留在这里，不占 GUI 线程。
class RustWorker final : public QObject {
    Q_OBJECT
public:
    explicit RustWorker(QString dataDir)
        : dataDir_(std::move(dataDir)) {}

public slots:
    void initialize() {
        try {
            const QByteArray data = dataDir_.toUtf8();
            library_.emplace(musea::new_library(rust::Str(data.constData(), data.size())));
            qWarning() << "[worker] library initialized ok";
            const float volume = (*library_)->restored_volume();
            emit initialized(QString(), volume, (*library_)->play_order());
        } catch (const rust::Error& e) {
            emit initialized(qstr(e.what()), 0.7f, 0);
        }
    }

    void importLink(const QString& input) {
        const QByteArray bytes = input.toUtf8();
        emit importReady(queueOperation([this, bytes] { return (*library_)->open(rust::Str(bytes.constData(), bytes.size())); }));
    }
    void playResult(const QString& bvid) {
        if (!library_) return;
        const auto bytes = bvid.toUtf8();
        try {
            const auto result = (*library_)->enqueue_video(rust::Str(bytes.constData(), bytes.size()));
            emit queueReady(toQueueResult(result.snapshot), false);
            play(result.first_entry_id);
        } catch (const rust::Error& e) {
            emit playbackReady(PlayInfo{}, qstr(e.what()));
        }
    }

    void parts(quint64 request, const QString& bvid) {
        if (!library_) {
            emit partsReady(request, {}, {}, QStringLiteral("播放器尚未初始化"));
            return;
        }
        try {
            const auto bytes = bvid.toUtf8();
            const auto details = (*library_)->video_parts(rust::Str(bytes.constData(), bytes.size()));
            QVariantList rows;
            rows.reserve(static_cast<qsizetype>(details.parts.size()));
            for (const auto& part : details.parts) {
                rows.append(QVariantMap{{"cid", QString::number(part.cid)}, {"name", qstr(part.name)},
                                        {"duration", part.duration_secs}});
            }
            refreshFavorites();
            emit partsReady(request, {{"title", qstr(details.title)}, {"artist", qstr(details.artist)},
                                      {"cover", qstr(details.cover)}}, rows, {});
        } catch (const rust::Error& e) {
            emit partsReady(request, {}, {}, qstr(e.what()));
        }
    }

    void enqueueVideo(const QString& bvid) {
        const auto bytes = bvid.toUtf8();
        callQueue([this, bytes] {
            return (*library_)->enqueue_video(rust::Str(bytes.constData(), bytes.size())).snapshot;
        });
    }

    void remove(quint64 entryId) {
        callQueue([this, entryId] { return (*library_)->remove(entryId); });
    }
    void removeDuplicates() { callQueue([this] { return (*library_)->remove_duplicates(); }); }
    void refreshQueue() { callQueue([this] { return (*library_)->queue_snapshot(); }); }
    void publishPreview(quint64 request, const QString& bvid, quint64 cid, const QString& upstream) {
        if (!library_) return;
        const auto id = bvid.toUtf8(), source = upstream.toUtf8();
        try {
            const auto local = (*library_)->publish_preview(rust::Str(id.constData(), id.size()), cid,
                rust::Str(source.constData(), source.size()));
            emit previewPublished(request, QUrl(qstr(local)), {});
        } catch (const rust::Error& e) { emit previewPublished(request, {}, qstr(e.what())); }
    }
    void clearPreview() { if (library_) (*library_)->clear_preview(); }
    void loadPlaylist(qint64 id) { callQueue([this, id] { return (*library_)->load_playlist(id); }); }

    void play(quint64 entryId) { callPlayback([this, entryId] { return (*library_)->play(entryId); }); }
    void next() { callPlayback([this] { return (*library_)->next(); }); }
    void previous() { callPlayback([this] { return (*library_)->previous(); }); }
    void retry() { callPlayback([this] { return (*library_)->retry(); }); }
    void refreshPlayback() { callPlayback([this] { return (*library_)->playback(); }); }
    void reportReady(quint64 session) { callPlayback([this, session] { return (*library_)->report_ready(session); }); }
    /// 播放器出错。`kind` 是 QMediaPlayer::Error；`position` 是界面内存里最后有效的播放位置；
    /// `generation` 是界面发出这份报告时的取消代次。
    void reportFailure(quint64 session, int kind, const QString& reason, quint64 position, quint64 generation) {
        const QByteArray bytes = reason.toUtf8();
        callPlayback([this, session, kind, bytes, position, generation] {
            return (*library_)->report_failure(session, static_cast<uint8_t>(kind), rust::Str(bytes.constData(), bytes.size()), position, generation);
        });
    }
    void reportPause(quint64 session, bool paused) {
        callPlayback([this, session, paused] { return (*library_)->report_pause(session, paused); });
    }
    void reportEnded(quint64 session, quint64 position, quint64 duration, quint64 generation) {
        callPlayback([this, session, position, duration, generation] { return (*library_)->report_ended(session, position, duration, generation); });
    }

    void savePlaylist(const QString& name) {
        if (!library_) return;
        const QByteArray bytes = name.toUtf8();
        try {
            (*library_)->save_playlist(rust::Str(bytes.constData(), bytes.size()));
            emit saved(QString());
        } catch (const rust::Error& e) { emit saved(qstr(e.what())); }
    }
    void refreshPlaylists() {
        if (!library_) return;
        try { emit playlistsReady(toPlaylistRows((*library_)->playlists()), QString()); }
        catch (const rust::Error& e) { emit playlistsReady({}, qstr(e.what())); }
    }
    void deletePlaylist(qint64 id) {
        if (!library_) return;
        try { (*library_)->delete_playlist(id); emit saved(QString()); }
        catch (const rust::Error& e) { emit saved(qstr(e.what())); }
    }
    void refreshProviders() {
        if (!library_) return;
        try {
            (*library_)->sync_sources();
            emit providersReady(toProviderRows((*library_)->providers()), qstr((*library_)->preferred_name_provider()),
                                qstr((*library_)->curated_mode()), (*library_)->playable_only(), qstr((*library_)->database_backup()), {});
        } catch (const rust::Error& e) { emit providersReady({}, {}, {}, true, {}, qstr(e.what())); }
    }

    void configure(const QString& key, const QString& value) {
        if (!library_) return;
        try {
            const auto bytes = value.toUtf8();
            const rust::Str input(bytes.constData(), bytes.size());
            if (key == "curated") (*library_)->set_curated_mode(input);
            else if (key == "playableOnly") (*library_)->set_playable_only(value == "on");
            else if (key == "nickname") (*library_)->set_preferred_name_provider(input);
            else {
                const auto id = key.toUtf8();
                (*library_)->set_provider_enabled(rust::Str(id.constData(), id.size()), value == "on");
            }
        } catch (const rust::Error& e) { emit providersReady({}, {}, {}, true, {}, qstr(e.what())); return; }
        refreshProviders();
    }

    void refreshRecent() {
        if (!library_) return;
        try {
            QVariantList rows;
            for (const auto& track : (*library_)->recent()) rows.append(toTrackMap(track));
            emit recentReady(rows);
        } catch (const rust::Error& e) { emit playbackReady({}, qstr(e.what())); }
    }

    void playLibraryTrack(const QString& key, bool recent) {
        const auto bytes = key.toUtf8();
        callFavoritePlayback([this, bytes, recent] {
            const rust::Str id(bytes.constData(), bytes.size());
            return recent ? (*library_)->play_recent(id) : (*library_)->play_favorite(id);
        });
    }

    void setFavorite(const QString& provider, const QString& sourceId, const QString& title, const QString& artist, const QString& cover, bool favorite) {
        const auto key = provider == "bilibili" ? sourceId : provider + u':' + sourceId;
        if (!library_) {
            emit favoriteToggled(key, QStringLiteral("播放器尚未初始化"));
            return;
        }
        try {
            if (favorite) {
                (*library_)->add_favorite(musea::Track{provider.toStdString(), sourceId.toStdString(), title.toStdString(),
                                                       artist.toStdString(), cover.toStdString(), {}, 0});
            } else {
                const auto bytes = (provider + u':' + sourceId).toUtf8();
                (*library_)->remove_favorite(rust::Str(bytes.constData(), bytes.size()));
            }
            refreshFavorites();
            emit favoriteToggled(key, {});
        } catch (const rust::Error& e) { emit favoriteToggled(key, qstr(e.what())); }
    }


    void playSongs(const QVariantList& rows) {
        callFavoritePlayback([&] {
            std::vector<musea::Track> tracks;
            tracks.reserve(rows.size());
            for (const auto& value : rows) {
                const auto row = value.toMap();
                tracks.push_back(musea::Track{
                    row["provider"].toString().toStdString(), row["id"].toString().toStdString(),
                    row["title"].toString().toStdString(), row["author"].toString().toStdString(),
                    row.value("originalCover", row["cover"]).toString().toStdString(), {}, 0});
            }
            return (*library_)->play_songs({tracks.data(), tracks.size()});
        });
    }
    void playAllFavorites() { callFavoritePlayback([this] { return (*library_)->play_all_favorites(); }); }
    void refreshFavorites() {
        if (!library_) return;
        QVariantList rows;
        try {
            for (const auto& track : (*library_)->favorites()) {
                rows.append(toTrackMap(track));
            }
            emit favoritesReady(rows, QString());
        } catch (const rust::Error& e) { emit favoritesReady(rows, qstr(e.what())); }
    }
    void saveSeek(quint64 session, quint64 ms) {
        if (!library_) return;
        try { (*library_)->save_seek(session, ms); } catch (const rust::Error&) {}
    }
    void setProgress(quint64 session, quint64 ms) {
        if (!library_) return;
        try { (*library_)->set_progress(session, ms); } catch (const rust::Error&) {}
    }
    void setVolume(float volume) {
        if (!library_) return;
        try { (*library_)->set_volume(volume); } catch (const rust::Error&) {}
    }
    void setPlayOrder(int order) {
        if (!library_) return;
        try {
            (*library_)->set_play_order(static_cast<uint8_t>(order));
            emit playOrderReady(order, (*library_)->has_next(), (*library_)->has_previous(), {});
        } catch (const rust::Error& e) {
            emit playOrderReady(order, false, false, qstr(e.what()));
        }
    }

signals:
    void partsReady(quint64 request, QVariantMap video, QVariantList rows, QString error);
    void providersReady(QVariantList rows, QString nicknameProvider, QString curated, bool playableOnly, QString backup, QString error);
    void recentReady(QVariantList rows);
    void initialized(QString error, float volume, int playOrder);
    void playOrderReady(int order, bool hasNext, bool hasPrevious, QString error);
    void queueReady(QueueResult result, bool finishAction = true);
    void importReady(QueueResult result);
    void previewPublished(quint64 request, QUrl source, QString error);
    void playbackReady(PlayInfo info, QString error);
    void playlistsReady(QList<PlaylistRow> rows, QString error);
    void favoriteToggled(QString key, QString error);
    void favoritesReady(QVariantList rows, QString error);
    void saved(QString error);

private:
    template <typename Fn>
    QueueResult queueOperation(Fn fn) {
        QueueResult result;
        if (!library_) {
            result.message = QStringLiteral("播放器尚未初始化");
            return result;
        }
        try { return toQueueResult(fn()); }
        catch (const rust::Error& e) { result.message = qstr(e.what()); }
        return result;
    }
    template <typename Fn>
    void callQueue(Fn fn) { emit queueReady(queueOperation(fn)); }
    template <typename Fn>
    void callPlayback(Fn fn) {
        if (!library_) return;
        try {
            const auto result = fn();
            if (result.queue_changed) emit queueReady(toQueueResult((*library_)->queue_snapshot()), false);
            emit playbackReady(toPlayInfo(result), {});
        }
        catch (const rust::Error& e) { emit playbackReady(PlayInfo{}, qstr(e.what())); }
    }

    template <typename Fn>
    void callFavoritePlayback(Fn fn) {
        if (!library_) {
            emit playbackReady(PlayInfo{}, QStringLiteral("播放器尚未初始化"));
            return;
        }
        try {
            const auto result = fn();
            emit queueReady(toQueueResult(result.snapshot), false);
            emit playbackReady(toPlayInfo(result.playback), {});
        } catch (const rust::Error& e) { emit playbackReady(PlayInfo{}, qstr(e.what())); }
    }

    QString dataDir_;
    std::optional<rust::Box<musea::Library>> library_;
};

class QueueModel final : public QAbstractListModel {
    Q_OBJECT
public:
    enum Role { EntryId = Qt::UserRole + 1, Bvid, Cid, Title, Artist, Cover, Provider, Key };
    Q_ENUM(Role)

    int rowCount(const QModelIndex& parent = {}) const override {
        return parent.isValid() ? 0 : static_cast<int>(rows_.size());
    }
    QVariant data(const QModelIndex& index, int role) const override {
        if (!index.isValid() || index.row() < 0 || index.row() >= rows_.size()) return {};
        const Row& row = rows_.at(index.row());
        switch (role) {
            case EntryId: return row.entryId;
            case Bvid: return row.bvid;
            case Cid: return row.cid;
            case Provider: return row.provider;
            case Key: return row.key;
            case Title: return row.title;
            case Artist: return row.artist;
            case Cover: return row.cover;
            default: return {};
        }
    }
    QHash<int, QByteArray> roleNames() const override {
        return {{EntryId, "entryId"}, {Bvid, "bvid"}, {Cid, "cid"},
                {Title, "title"}, {Artist, "artist"}, {Cover, "cover"}, {Provider, "provider"}, {Key, "trackKey"}};
    }
    void reset(QList<Row> rows) {
        beginResetModel();
        rows_ = std::move(rows);
        endResetModel();
    }
    quint64 entryIdAt(int row) const {
        return (row >= 0 && row < rows_.size()) ? rows_.at(row).entryId : 0;
    }
    int rowForEntry(quint64 entryId) const {
        for (int row = 0; row < rows_.size(); ++row) {
            if (rows_.at(row).entryId == entryId) return row;
        }
        return -1;
    }
    quint64 entryIdForPart(const QString& bvid, quint64 cid) const {
        for (const auto& row : rows_) {
            if (row.bvid == bvid && row.cid == QString::number(cid)) return row.entryId;
        }
        return 0;
    }

private:
    QList<Row> rows_;
};

class PlaylistModel final : public QAbstractListModel {
    Q_OBJECT
public:
    enum Role { Id = Qt::UserRole + 1, Name, Count };
    Q_ENUM(Role)

    int rowCount(const QModelIndex& parent = {}) const override {
        return parent.isValid() ? 0 : static_cast<int>(rows_.size());
    }
    QVariant data(const QModelIndex& index, int role) const override {
        if (!index.isValid() || index.row() < 0 || index.row() >= rows_.size()) return {};
        const PlaylistRow& row = rows_.at(index.row());
        switch (role) {
            case Id: return row.id;
            case Name: return row.name;
            case Count: return row.count;
            default: return {};
        }
    }
    QHash<int, QByteArray> roleNames() const override {
        return {{Id, "id"}, {Name, "name"}, {Count, "count"}};
    }
    void reset(QList<PlaylistRow> rows) {
        beginResetModel();
        rows_ = std::move(rows);
        endResetModel();
    }
    qint64 idAt(int row) const { return (row >= 0 && row < rows_.size()) ? rows_.at(row).id : 0; }

private:
    QList<PlaylistRow> rows_;
};

/// GUI 侧控制器：只做展示与意图转发，业务规则全在 Rust。
/// 播放器按加载隔离：每次加载新源都换全新 QMediaPlayer 实例，回执携带
/// 实例创建时捕获的会话号；旧实例销毁后其排队中的迟到事件一并丢弃，
/// 因此 A 的错误/曲终永远不会被记到 B 头上（不依赖全局 session 的读取时机）。
class Controller final : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool subtitlesEnabled READ subtitlesEnabled NOTIFY lyricsChanged)
    Q_PROPERTY(QVariantList lyricRows MEMBER lyricRows_ NOTIFY lyricsChanged)
    Q_PROPERTY(QString lyricStatus MEMBER lyricStatus_ NOTIFY lyricsChanged)
    Q_PROPERTY(QString subtitleLanguage MEMBER subtitleLanguage_ NOTIFY lyricsChanged)
    Q_PROPERTY(bool subtitlesBusy MEMBER subtitlesBusy_ NOTIFY lyricsChanged)
    Q_PROPERTY(bool subtitleNeedsLogin MEMBER subtitleNeedsLogin_ NOTIFY lyricsChanged)
    Q_PROPERTY(QVariantList providers READ providerRows NOTIFY sourcesChanged)
    Q_PROPERTY(QVariantList activeAccounts READ activeAccounts NOTIFY sourcesChanged)
    Q_PROPERTY(QString displayName READ displayName NOTIFY sourcesChanged)
    Q_PROPERTY(QVariantList recentRows MEMBER recentRows_ NOTIFY recentChanged)
    Q_PROPERTY(QString preferredNameProvider MEMBER preferredNameProvider_ NOTIFY sourcesChanged)
    Q_PROPERTY(bool playableOnly MEMBER playableOnly_ NOTIFY sourcesChanged)
    Q_PROPERTY(QString curatedMode MEMBER curatedMode_ NOTIFY sourcesChanged)
    Q_PROPERTY(QString databaseBackup MEMBER backup_ NOTIFY sourcesChanged)
    Q_PROPERTY(bool biliActive MEMBER biliActive_ NOTIFY sourcesChanged)
    Q_PROPERTY(QString currentKey MEMBER currentKey_ NOTIFY displayChanged)
    Q_PROPERTY(QString accountName MEMBER accountName_ NOTIFY accountChanged)
    Q_PROPERTY(QString accountAvatar MEMBER accountAvatar_ NOTIFY accountChanged)
    Q_PROPERTY(QVariantMap cachedHome MEMBER cachedHome_ NOTIFY sourcesChanged)
    Q_PROPERTY(QVariantList musicSources READ musicSources NOTIFY sourcesChanged)
    Q_PROPERTY(QString loginProvider MEMBER loginProvider_ NOTIFY loginChanged)
    Q_PROPERTY(QString loginState MEMBER loginState_ NOTIFY loginChanged)
    Q_PROPERTY(QString loginQr MEMBER loginQr_ NOTIFY loginChanged)
    Q_PROPERTY(QString loginError MEMBER loginError_ NOTIFY loginChanged)
    Q_PROPERTY(QVariantList discoveryRows MEMBER discoveryRows_ NOTIFY discoveryChanged)
    Q_PROPERTY(QVariantList bundledPicks READ bundledPicks CONSTANT)
    Q_PROPERTY(QVariantList relatedRows MEMBER relatedRows_ NOTIFY discoveryChanged)
    Q_PROPERTY(QString relatedTitle MEMBER relatedTitle_ NOTIFY discoveryChanged)
    Q_PROPERTY(QString discoveryError MEMBER discoveryError_ NOTIFY discoveryChanged)
    Q_PROPERTY(bool discoveryBusy MEMBER discoveryBusy_ NOTIFY discoveryChanged)
    Q_PROPERTY(QVariantList artistRows MEMBER artistRows_ NOTIFY artistsChanged)
    Q_PROPERTY(QObject* listeningLetters READ listeningLetters CONSTANT)
    Q_PROPERTY(QVariantList searchRows MEMBER searchRows_ NOTIFY searchChanged)
    Q_PROPERTY(QString searchError MEMBER searchError_ NOTIFY searchChanged)
    Q_PROPERTY(bool searchBusy MEMBER searchBusy_ NOTIFY searchChanged)
    Q_PROPERTY(bool searchHasMore MEMBER searchHasMore_ NOTIFY searchChanged)
    Q_PROPERTY(int searchPage MEMBER searchPage_ NOTIFY searchChanged)
    Q_PROPERTY(QAbstractListModel* queue READ queueModel CONSTANT)
    Q_PROPERTY(quint64 queueDuplicateCount MEMBER queueDuplicateCount_ NOTIFY queueDuplicateCountChanged)
    Q_PROPERTY(QAbstractListModel* playlists READ playlistModel CONSTANT)
    Q_PROPERTY(QVariantList favoriteRows MEMBER favoriteRows_ NOTIFY favoritesChanged)
    Q_PROPERTY(QVariantList favoriteIds MEMBER favoriteIds_ NOTIFY favoritesChanged)
    Q_PROPERTY(QVariantMap firstPartIds MEMBER firstPartIds_ NOTIFY displayChanged)
    Q_PROPERTY(QMediaPlayer* media READ media NOTIFY mediaChanged)
    Q_PROPERTY(QObject* videoPreview READ videoPreview CONSTANT)
    Q_PROPERTY(QString videoPreviewError MEMBER videoPreviewError_ NOTIFY videoPreviewErrorChanged)
    Q_PROPERTY(QString currentBvid MEMBER currentBvid_ NOTIFY displayChanged)
    Q_PROPERTY(QString currentCid READ currentCid NOTIFY displayChanged)
    Q_PROPERTY(QString title MEMBER title_ NOTIFY displayChanged)
    Q_PROPERTY(QString artist MEMBER artist_ NOTIFY displayChanged)
    Q_PROPERTY(QString cover MEMBER cover_ NOTIFY displayChanged)
    Q_PROPERTY(QString coverThumbnail MEMBER coverThumbnail_ NOTIFY displayChanged)
    Q_PROPERTY(bool playbackRestored MEMBER playbackRestored_ NOTIFY playbackRestoredChanged)
    Q_PROPERTY(QString message MEMBER message_ NOTIFY messageChanged)
    Q_PROPERTY(QString loadingHint MEMBER loadingHint_ NOTIFY loadingHintChanged)
    /// 播放按钮应显示的状态：出错待处理或恢复加载期间取用户的播放意图，其余时候取播放器的真实状态。
    Q_PROPERTY(bool playIntent MEMBER playIntent_ NOTIFY playIntentChanged)
    Q_PROPERTY(qint64 recoveryDuration MEMBER recoveryDuration_ NOTIFY recoveryDurationChanged)
    Q_PROPERTY(QString state MEMBER state_ NOTIFY stateChanged)
    Q_PROPERTY(bool busy MEMBER busy_ NOTIFY busyChanged)
    Q_PROPERTY(bool hasNext MEMBER hasNext_ NOTIFY navChanged)
    Q_PROPERTY(bool hasPrevious MEMBER hasPrevious_ NOTIFY navChanged)
    Q_PROPERTY(quint64 currentEntryId MEMBER entryId_ NOTIFY sessionChanged)
    Q_PROPERTY(qreal volume MEMBER volume_ NOTIFY volumeChanged)
    Q_PROPERTY(int playOrder MEMBER playOrder_ NOTIFY playOrderChanged)
    Q_PROPERTY(bool canSetPlayOrder READ canSetPlayOrder NOTIFY playOrderChanged)

public:
    Controller(RustWorker* worker, SearchWorker* search, SearchWorker* artistWorker, const QString& cacheDir, const QString& configDir)
        : history_(QDir(configDir).filePath("home.ini"), QSettings::IniFormat), cache_(cacheDir), listeningLetters_(cache_), worker_(worker) {
        connect(this, &Controller::accountChanged, this, &Controller::sourcesChanged);
        output_.setVolume(0.7f);
        progressClock_.start();
        loadingHintTimer_.setSingleShot(true);
        loadingHintTimer_.setInterval(800);
        recoveryTimer_.setSingleShot(true);
        recoveryTimer_.setTimerType(Qt::PreciseTimer);
        resetPlayer(0);
        connect(this, &Controller::askProviders, worker, &RustWorker::refreshProviders, Qt::QueuedConnection);
        connect(this, &Controller::askConfigure, worker, &RustWorker::configure, Qt::QueuedConnection);
        connect(this, &Controller::askRecent, worker, &RustWorker::refreshRecent, Qt::QueuedConnection);
        connect(worker, &RustWorker::recentReady, this, [this](const QVariantList& rows) {
            recentRows_ = rows;
            emit recentChanged();
        });
        connect(worker, &RustWorker::providersReady, this, [this](const QVariantList& rows, const QString& preferred,
                const QString& curated, bool playableOnly, const QString& backup, const QString& error) {
            if (!error.isEmpty()) { setMessage(error); return; }
            const auto before = activeAccounts();
            const bool wasActive = biliActive_;
            const bool wasDisabled = std::any_of(providers_.cbegin(), providers_.cend(), [](const QVariant& value) {
                const auto prev = value.toMap();
                return prev["id"] == "bilibili" && !prev["enabled"].toBool();
            });
            for (const auto& value : rows) {
                const auto row = value.toMap();
                const QString id = row["id"].toString();
                if (id == "bilibili" || !row["enabled"].toBool() || row["signedIn"].toBool()) continue;
                const bool enabledBefore = std::any_of(providers_.cbegin(), providers_.cend(), [&](const QVariant& item) {
                    const auto prev = item.toMap();
                    return prev["id"] == id && prev["enabled"].toBool();
                });
                if (!enabledBefore) emit askRestoreMusic(id);
            }
            providers_ = rows;
            preferredNameProvider_ = preferred;
            curatedMode_ = curated;
            backup_ = backup;
            biliActive_ = false;
            for (const auto& value : rows) {
                const auto row = value.toMap();
                if (wasDisabled && row["id"] == "bilibili" && row["enabled"].toBool() && !row["signedIn"].toBool())
                    emit askRestoreLogin();
                if (!row["enabled"].toBool() || !row["signedIn"].toBool() || !row["notice"].toString().isEmpty()) continue;
                if (row["id"] == "bilibili") biliActive_ = true;
            }
            // 登录本身不代表插件已开放评论。没有评论能力时只显示本地编辑来信。
            listeningLetters_.setEnabled(false);
            const bool filterChanged = playableOnly_ != playableOnly;
            playableOnly_ = playableOnly;
            if (filterChanged) cachedHome_.clear();
            const bool sourcesChangedNow = filterChanged || before != activeAccounts();
            if (sourcesChangedNow) {
#ifndef NDEBUG
                qDebug() << "[providers] active count" << activeAccounts().size();
#endif
                ++searchRequest_;
                searchRows_.clear();
                searchError_.clear();
                searchPage_ = 0;
                searchBusy_ = searchHasMore_ = false;
                emit searchChanged();
            }
            if (wasActive != biliActive_) {
                ++sourceGeneration_;
                ++relatedRequest_;
                ++discoveryRequest_;
                discoveryBusy_ = relatedBusy_ = artistRefreshed_ = false;
                relatedSeed_.clear();
                relatedRows_.clear();
                discoveryRows_.clear();
                artistRows_.clear();
                if (biliActive_) {
                    const auto cached = cache_.loadSection(QStringLiteral("music-picks"));
                    discoveryRows_ = cached.rows;
                    refreshDiscovery();
                } else {
                    videoPreview_.setSource({});
                    emit askClearPreview();
                }
                emit searchChanged();
                emit discoveryChanged();
                emit artistsChanged();
            }
            emit sourcesChanged();
            if (sourcesChangedNow) {
                emit askRefreshQueue();
                emit askRefreshPlayback();
                emit askRefreshFavorites();
                emit askRecent();
            }
        });
        connect(worker, &RustWorker::initialized, this, [this](const QString& error, float volume, int playOrder) {
            setBusy(false);
            if (!error.isEmpty()) {
                // 初始化失败：只提示，不发起任何依赖 Rust 库的刷新请求。
                setMessage(error);
                markPlaybackRestored();
                return;
            }
            output_.setVolume(volume);
            volume_ = volume;
            emit volumeChanged();
            playOrder_ = playOrder;
            canSetPlayOrder_ = true;
            emit playOrderChanged();
            emit askProviders();
            emit askRestoreLogin();
            emit askRefreshPlayback();
            emit askRefreshQueue();
            emit askRefreshPlaylists();
            emit askRefreshFavorites();
        });
        connect(this, &Controller::askSubtitles, search, &SearchWorker::subtitles, Qt::QueuedConnection);
        connect(this, &Controller::askResolvePreview, search, &SearchWorker::resolvePreview, Qt::QueuedConnection);
        connect(this, &Controller::askPublishPreview, worker, &RustWorker::publishPreview, Qt::QueuedConnection);
        connect(this, &Controller::askClearPreview, worker, &RustWorker::clearPreview, Qt::QueuedConnection);
        connect(search, &SearchWorker::previewResolved, this, [this](quint64 request, const QString& source, const QString& error) {
            if (request != previewRequest_ || !previewWanted_) return;
            if (!error.isEmpty()) setPreviewError(error);
            else emit askPublishPreview(request, currentBvid_, currentCid_, source);
        });
        connect(worker, &RustWorker::previewPublished, this, [this](quint64 request, const QUrl& source, const QString& error) {
            if (request != previewRequest_ || !previewWanted_) return;
            if (!error.isEmpty()) setPreviewError(error);
            else videoPreview_.setSource(source);
        });
        connect(&videoPreview_, &VideoPreview::failed, this, [this] {
            setPreviewError(QStringLiteral("画面暂未加载，可重试。"));
            videoPreview_.setSource({});
            emit askClearPreview();
        });
        connect(search, &SearchWorker::subtitlesReady, this, [this](quint64 request, const QVariantList& rows, const QString& status,
                                                                  const QString& language, bool needsLogin) {
            if (request != lyricRequest_) return;
            lyricRows_ = rows;
            lyricStatus_ = status;
            subtitleLanguage_ = language;
            subtitlesBusy_ = false;
            subtitleNeedsLogin_ = needsLogin;
            emit lyricsChanged();
        });
        connect(this, &Controller::askRestoreMusic, search, &SearchWorker::restoreMusic, Qt::QueuedConnection);
        connect(this, &Controller::askMusicLogin, search, &SearchWorker::musicLogin, Qt::QueuedConnection);
        connect(this, &Controller::askMusicPoll, search, &SearchWorker::musicPoll, Qt::QueuedConnection);
        connect(this, &Controller::askMusicCommit, search, &SearchWorker::musicCommit, Qt::QueuedConnection);
        connect(this, &Controller::askMusicLogout, search, &SearchWorker::musicLogout, Qt::QueuedConnection);
        connect(this, &Controller::askCatalog, search, &SearchWorker::browse, Qt::QueuedConnection);
        connect(search, &SearchWorker::catalogReady, this, &Controller::catalogReady);
        connect(search, &SearchWorker::cacheTagsReady, this, [this](const QVariantMap& tags) {
            if (tags == cacheTags_) return;
            for (auto it = cacheTags_.cbegin(); it != cacheTags_.cend(); ++it) {
                if (tags.value(it.key()) != it.value()) clearHome(it.key());
            }
            cacheTags_ = tags;
            cachedHome_.clear();
            for (auto it = tags.cbegin(); it != tags.cend(); ++it) {
                if (it.key() == "bilibili") continue;
                for (const auto& kind : {"daily", "recommend", "artists"}) {
                    const auto section = cache_.loadSection("home-" + it.key() + "-" + kind);
                    if (!section.rows.isEmpty() && section.seed == catalogTag(it.key()))
                        cachedHome_.insert(QString::fromLatin1(kind) + ':' + it.key(), section.rows);
                }
            }
#ifndef NDEBUG
            qDebug() << "[startup-cache] restored sections" << cachedHome_.size();
#endif
            emit sourcesChanged();
        });
        connect(search, &SearchWorker::musicProfile, this, [this](const QString& id, const QString& name, const QString& avatar, const QString& membership) {
            if (name.isEmpty()) profiles_.remove(id);
            else profiles_.insert(id, {{"nickname", name}, {"avatar", avatar}, {"membership", membership}});
        });
        connect(search, &SearchWorker::musicAccountChanged, this, [this](quint64 attempt, const QString&, const QString& error) {
            if (attempt && attempt != loginAttempt_) return;
            if (attempt) {
                loginQr_.clear();
                loginError_ = error;
                loginState_ = error.isEmpty() ? "done" : "error";
                emit loginChanged();
            } else if (!error.isEmpty()) setMessage(error);
            emit askProviders();
        });
        connect(this, &Controller::askGenerateLogin, search, &SearchWorker::generateLogin, Qt::QueuedConnection);
        connect(this, &Controller::askPollLogin, search, &SearchWorker::pollLogin, Qt::QueuedConnection);
        connect(this, &Controller::askCommitLogin, search, &SearchWorker::commitLogin, Qt::QueuedConnection);
        connect(this, &Controller::askRestoreLogin, search, &SearchWorker::restoreLogin, Qt::QueuedConnection);
        connect(this, &Controller::askCancelLogin, search, &SearchWorker::cancelLogin, Qt::QueuedConnection);
        connect(this, &Controller::askSignOut, search, &SearchWorker::signOut, Qt::QueuedConnection);
        connect(search, &SearchWorker::loginQrReady, this, [this](quint64 attempt, const QString& image, const QString& error) {
            if (attempt != loginAttempt_) return;
            loginQr_ = image;
            loginError_ = error;
            loginState_ = error.isEmpty() ? QStringLiteral("waiting") : QStringLiteral("error");
            emit loginChanged();
        });
        connect(search, &SearchWorker::loginPollReady, this, [this](quint64 attempt, const QString& status, const QString& error) {
            if (attempt != loginAttempt_) return;
            loginPolling_ = false;
            loginError_ = error;
            if (status == QStringLiteral("confirmed")) {
                loginState_ = QStringLiteral("committing");
                if (loginProvider_ == "bilibili") emit askCommitLogin(attempt);
                else emit askMusicCommit(attempt);
            } else {
                loginState_ = error.isEmpty() ? status : QStringLiteral("error");
                if (loginState_ == QStringLiteral("error") || loginState_ == QStringLiteral("expired")) loginQr_.clear();
            }
            emit loginChanged();
        });
        connect(search, &SearchWorker::accountReady, this, [this](quint64 attempt, const QString& name, const QString& error, const QString& notice, const QString& face) {
            if (attempt != 0 && attempt != loginAttempt_) return;
            const bool restoring = loginState_ == QStringLiteral("restoring");
            loginQr_.clear();
            loginError_ = error;
            loginState_ = error.isEmpty() ? QStringLiteral("idle") : QStringLiteral("error");
            if (error.isEmpty()) {
                if (name.isEmpty() && !accountName_.isEmpty()) {
                    for (const auto& section : {"music-picks", "artists", "related"})
                        cache_.removeSection(QString::fromLatin1(section));
                    for (const auto& field : {"lastPlayed", "lastTitle", "lastFavorite", "recent", "heroes"})
                        history_.remove(QString::fromLatin1(field));
                }
                accountName_ = name;
                QUrl avatar(face);
                if (avatar.scheme() == QStringLiteral("http")) avatar.setScheme(QStringLiteral("https"));
                accountAvatarSource_ = name.isEmpty() ? QString() : avatar.toString();
                accountAvatar_ = cache_.localCover(accountAvatarSource_);
                if (accountAvatar_.isEmpty() && !accountAvatarSource_.isEmpty()) {
                    const auto source = accountAvatarSource_;
                    cache_.fetchCover(source, [this, source](const QString& local) {
                        if (source != accountAvatarSource_) return;
                        accountAvatar_ = local.isEmpty() ? source : local;
                        emit accountChanged();
                    });
                }
                emit askProviders();
                emit accountChanged();
                if (!notice.isEmpty()) setMessage(notice);
            } else if (restoring) {
                emit askProviders();
            }
            emit loginChanged();
        });
        connect(this, &Controller::askComments, search, &SearchWorker::comments, Qt::QueuedConnection);
        connect(search, &SearchWorker::commentsReady, this, &Controller::commentsAvailable);
        connect(this, &Controller::askDiscovery, artistWorker, &SearchWorker::discover, Qt::QueuedConnection);
        connect(artistWorker, &SearchWorker::discoveryReady, this, &Controller::applyDiscovery);
        connect(search, &SearchWorker::searchReady, this, [this](quint64 request, const QVariantList& rows, quint32 page, bool hasMore, const QString& error) {
            if (request != searchRequest_ || activeAccounts().isEmpty()) return;
            searchBusy_ = false;
            searchError_ = error;
            if (error.isEmpty()) {
                searchRows_ = rows;
                searchPage_ = static_cast<int>(page);
                searchHasMore_ = hasMore;
            }
            emit searchChanged();
        });
        connect(this, &Controller::askSearch, search, &SearchWorker::search, Qt::QueuedConnection);
        connect(this, &Controller::askParts, worker, &RustWorker::parts, Qt::QueuedConnection);
        connect(worker, &RustWorker::partsReady, this, &Controller::partsAvailable);
        connect(this, &Controller::askEnqueueVideo, worker, &RustWorker::enqueueVideo, Qt::QueuedConnection);
        connect(this, &Controller::askPlaySongs, worker, &RustWorker::playSongs, Qt::QueuedConnection);
        connect(this, &Controller::askPlayResult, worker, &RustWorker::playResult, Qt::QueuedConnection);
        connect(worker, &RustWorker::queueReady, this, &Controller::applyQueue);
        connect(worker, &RustWorker::playlistsReady, this, [this](const QList<PlaylistRow>& rows, const QString& error) {
            setMessage(error);
            playlistModel_.reset(rows);
        });
        connect(worker, &RustWorker::saved, this, [this](const QString& error) {
            setMessage(error);
            if (error.isEmpty()) emit askRefreshPlaylists();
        });
        connect(worker, &RustWorker::playbackReady, this, &Controller::applyPlayback);

        connect(this, &Controller::askImportLink, worker, &RustWorker::importLink, Qt::QueuedConnection);
        connect(worker, &RustWorker::importReady, this, [this](const QueueResult& result) {
            if (result.ok) applyQueue(result, true);
            else setBusy(false);
            emit importFinished(result.ok, result.message);
        });
        connect(this, &Controller::askPlay, worker, &RustWorker::play, Qt::QueuedConnection);
        connect(this, &Controller::askNext, worker, &RustWorker::next, Qt::QueuedConnection);
        connect(this, &Controller::askPrevious, worker, &RustWorker::previous, Qt::QueuedConnection);
        connect(this, &Controller::askRetry, worker, &RustWorker::retry, Qt::QueuedConnection);
        connect(this, &Controller::askRemove, worker, &RustWorker::remove, Qt::QueuedConnection);
        connect(this, &Controller::askRemoveDuplicates, worker, &RustWorker::removeDuplicates, Qt::QueuedConnection);
        connect(this, &Controller::askReportReady, worker, &RustWorker::reportReady, Qt::QueuedConnection);
        connect(this, &Controller::askReportFailure, worker, &RustWorker::reportFailure, Qt::QueuedConnection);
        connect(this, &Controller::askReportPause, worker, &RustWorker::reportPause, Qt::QueuedConnection);
        connect(this, &Controller::askReportEnded, worker, &RustWorker::reportEnded, Qt::QueuedConnection);
        connect(&loadingHintTimer_, &QTimer::timeout, this, [this] {
            // 加载超过一小段时间仍未就绪：提示用户正在加载或恢复播放，而不只显示静止界面。
            if (!readyReported_ && !installedSource_.isEmpty())
                setLoadingHint(hintRecovering_ ? QStringLiteral("正在恢复播放…") : QStringLiteral("正在加载…"));
        });
        connect(&recoveryTimer_, &QTimer::timeout, this, [this] {
            if (recovering_) reportPlayerFailure(QMediaPlayer::NetworkError, QStringLiteral("恢复播放超时"));
        });
        connect(this, &Controller::askRefreshQueue, worker, &RustWorker::refreshQueue, Qt::QueuedConnection);
        connect(this, &Controller::askRefreshPlayback, worker, &RustWorker::refreshPlayback, Qt::QueuedConnection);
        connect(this, &Controller::askSavePlaylist, worker, &RustWorker::savePlaylist, Qt::QueuedConnection);
        connect(this, &Controller::askLoadPlaylist, worker, &RustWorker::loadPlaylist, Qt::QueuedConnection);
        connect(this, &Controller::askRefreshPlaylists, worker, &RustWorker::refreshPlaylists, Qt::QueuedConnection);
        connect(this, &Controller::askDeletePlaylist, worker, &RustWorker::deletePlaylist, Qt::QueuedConnection);
        connect(this, &Controller::askSetFavorite, worker, &RustWorker::setFavorite, Qt::QueuedConnection);
        connect(this, &Controller::askRefreshFavorites, worker, &RustWorker::refreshFavorites, Qt::QueuedConnection);
        connect(this, &Controller::askPlayFavorite, worker, &RustWorker::playLibraryTrack, Qt::QueuedConnection);
        connect(this, &Controller::askPlayAllFavorites, worker, &RustWorker::playAllFavorites, Qt::QueuedConnection);
        connect(this, &Controller::askDiscoverArtists, artistWorker, &SearchWorker::discoverArtists, Qt::QueuedConnection);
        connect(artistWorker, &SearchWorker::artistsReady, this, [this](quint64 generation, const QVariantList& rows, const QString& error) {
            if (generation != sourceGeneration_ || !biliActive_ || !error.isEmpty() || rows.isEmpty()) return;
            QVariantList merged;
            for (const auto& tag : {QStringLiteral("猜你喜欢 · UP 主"), QStringLiteral("热门 · UP 主")}) {

                const auto hasSource = std::any_of(rows.cbegin(), rows.cend(), [&tag](const QVariant& row) {
                    return row.toMap().value(QStringLiteral("tag")) == tag;
                });
                for (const auto& row : hasSource ? rows : artistRows_) {
                    if (row.toMap().value(QStringLiteral("tag")) == tag) merged.append(row);
                }
            }
            QSet<QString> names;
            artistRows_.clear();
            for (const auto& row : merged) {
                const auto name = row.toMap().value(QStringLiteral("name")).toString().toCaseFolded();
                if (!names.contains(name)) { names.insert(name); artistRows_.append(row); }
            }
            emit artistsChanged();
            cache_.saveSection(QStringLiteral("artists"), {artistRows_, {}, {}, true});
        });
        connect(worker, &RustWorker::favoriteToggled, this, [this](const QString& key, const QString& error) {
            pendingFavorites_.remove(key);
            if (!error.isEmpty()) setMessage(error);
        });
        connect(worker, &RustWorker::favoritesReady, this, [this](const QVariantList& rows, const QString& error) {
            if (!error.isEmpty()) { setMessage(error); return; }
            favoriteRows_ = rows;
            history_.setValue("lastFavorite", rows.isEmpty() ? QString() : rows.last().toMap().value("bvid").toString());
            favoriteIds_.clear();
            for (const auto& row : rows) {
                const auto track = row.toMap();
                favoriteIds_.append(track["provider"] == "bilibili" ? track["sourceId"] : track["key"]);
            }
            emit favoritesChanged();
            if (currentBvid_.isEmpty() && !rows.isEmpty()) {
                const auto newest = rows.last().toMap();
                const auto seed = newest.value("bvid").toString();
                if (seed != relatedSeed_) requestRelated(seed, newest.value("title").toString());
            }
            if (biliActive_ && !artistRefreshed_) {
                artistRefreshed_ = true;
                QStringList seeds;
                for (auto it = rows.crbegin(); it != rows.crend() && seeds.size() < 3; ++it) {
                    const auto bvid = it->toMap().value(QStringLiteral("bvid")).toString();
                    if (!bvid.isEmpty() && !seeds.contains(bvid)) seeds.append(bvid);
                }
                if (seeds.isEmpty() && !currentBvid_.isEmpty()) seeds.append(currentBvid_);
                emit askDiscoverArtists(sourceGeneration_, seeds.join(u'\n'));
            }
        });
        connect(this, &Controller::askSetProgress, worker, &RustWorker::setProgress, Qt::QueuedConnection);
        connect(this, &Controller::askSaveSeek, worker, &RustWorker::saveSeek, Qt::QueuedConnection);
        connect(this, &Controller::askSetVolume, worker, &RustWorker::setVolume, Qt::QueuedConnection);
        connect(this, &Controller::askSetPlayOrder, worker, &RustWorker::setPlayOrder, Qt::QueuedConnection);
        connect(worker, &RustWorker::playOrderReady, this, [this](int order, bool hasNext, bool hasPrevious, const QString& error) {
            canSetPlayOrder_ = true;
            if (error.isEmpty()) {
                playOrder_ = order;
                hasNext_ = hasNext;
                hasPrevious_ = hasPrevious;
                emit navChanged();
            } else {
                setMessage(error);
            }
            emit playOrderChanged();
        });
    }

    QVariantList providerRows() const {
        QVariantList rows;
        for (const auto& value : providers_) {
            auto row = value.toMap();
            const auto id = row.value("id").toString();
            if (id == "bilibili" && row["signedIn"].toBool()) {
                row["nickname"] = accountName_;
                row["avatar"] = accountAvatar_;
            } else if (row["signedIn"].toBool()) {
                const auto profile = profiles_.value(id);
                row["nickname"] = profile.value("nickname", row["name"]);
                row["avatar"] = profile.value("avatar");
                row["membership"] = profile.value("membership");
            }
            row["primary"] = id == preferredNameProvider_ && row["signedIn"].toBool() && row["enabled"].toBool();
            rows.append(row);
        }
        if (std::none_of(rows.cbegin(), rows.cend(), [](const QVariant& v) { return v.toMap()["primary"].toBool(); })) {
            for (auto& value : rows) {
                auto row = value.toMap();
                if (!row["signedIn"].toBool() || !row["enabled"].toBool()) continue;
                row["primary"] = true;
                value = row;
                break;
            }
        }
        return rows;
    }
    QVariantList activeAccounts() const {
        QVariantList result;
        for (const auto& value : providerRows()) {
            const auto row = value.toMap();
            if (row["active"].toBool())
                result.append(row);
        }
        return result;
    }
    QVariantList musicSources() const {
        QVariantList rows;
        for (const auto& v : activeAccounts())
            if (v.toMap()["id"] != "bilibili") rows.append(v);
        return rows;
    }

    Q_INVOKABLE quint64 browseMusic(const QString& id, const QString& kind, const QString& key) {
        const auto request = ++catalogRequest_;
        if (kind == "artists" || kind == "live" || kind == "liveVideos" || kind == "videos") {
            // 头像与现场搜索不阻塞扫码、榜单和用户主动搜索。
            QtConcurrent::run([id, kind, key]() -> QPair<QVariantList, QString> {
                try {
                    auto api = musea::new_video_search();
                    auto rows = api->music_browse(rust::Str(id.toStdString()), rust::Str(kind.toStdString()), rust::Str(key.toStdString()));
                    return {toVideoRows(rows), {}};
                } catch (const rust::Error& e) { return {{}, qstr(e.what())}; }
            }).then(this, [this, request, id, kind](QPair<QVariantList, QString> result) {
                emit catalogReady(request, id, kind, result.first, result.second);
            });
        } else emit askCatalog(request, id, kind, key);
        return request;
    }

    QString displayName() const {
        const auto rows = activeAccounts();
        for (const auto& value : rows) {
            const auto row = value.toMap();
            if (row["primary"].toBool()) return row["nickname"].toString();
        }
        return rows.value(0).toMap().value("nickname").toString();
    }

    QAbstractListModel* queueModel() { return &queueModel_; }
    QAbstractListModel* playlistModel() { return &playlistModel_; }
    QMediaPlayer* media() { return media_; }

    Q_INVOKABLE bool importLink(const QString& input) {
        const auto trimmed = input.trimmed();
        if (trimmed.isEmpty() || busy_) return false;
        cancelPendingRecovery();
        setBusy(true);
        setMessage(QString());
        emit askImportLink(trimmed);
        return true;
    }
    QObject* listeningLetters() { return &listeningLetters_; }

    QVariantList bundledPicks() const { return toVideoRows(musea::starter_picks()); }

    QString catalogTag(const QString& id) const {
        const auto tag = cacheTags_.value(id).toString();
        return tag.isEmpty() ? QString() : tag + (playableOnly_ ? ":playable" : ":all");
    }

    Q_INVOKABLE void rememberHome(const QString& id, const QString& kind, const QVariantList& rows) {
        if (rows.isEmpty()) return;
        const bool live = id == "bilibili";
        if (live ? (kind != "home" && kind != "live")
                 : (kind != "daily" && kind != "recommend" && kind != "artists")) return;
        const auto tag = live ? liveCacheTag() : catalogTag(id);
        if (tag.isEmpty()) return;
        const auto name = "home-" + id + "-" + kind;
        const auto saved = rows.mid(0, 32);
        if (!cache_.saveSection(name, {saved, tag})) return;
        // 只预取首屏和下一次轮换需要的封面，不把整张榜单下载到缓存。
        const auto covers = saved.mid(0, kind == "daily" ? 8 : 12);
        cache_.prepareSection(covers, [this](const QVariantList&) { trimStartupCache(); });
    }

    Q_INVOKABLE QVariantList cachedLive(const QString& kind) const {
        if (kind != "home" && kind != "live") return {};
        const auto tag = liveCacheTag();
        if (tag.isEmpty()) return {};
        const auto section = cache_.loadSection("home-bilibili-" + kind);
        return section.seed == tag ? section.rows : QVariantList{};
    }

    Q_INVOKABLE QString selectFeed(const QString& request) const {
        return qstr(musea::select_feed(rust::Str(request.toStdString())));
    }

    Q_INVOKABLE QString liveHistory() const {
        return history_.value("liveRounds", "{}").toString();
    }
    Q_INVOKABLE void saveLiveHistory(const QString& rounds) {
        history_.setValue("liveRounds", rounds);
    }

    Q_INVOKABLE void refreshDiscovery() {
        if (!biliActive_ || discoveryBusy_) return;
        discoveryBusy_ = true;
        discoveryError_.clear();
        emit discoveryChanged();
        emit askDiscovery(++discoveryRequest_, {});
    }

    Q_INVOKABLE void searchVideos(const QString& text, const QString& scope = {}) {
        const auto keyword = text.trimmed();
        if (activeAccounts().isEmpty() || keyword.isEmpty()) return;
        searchScope_ = scope;
        searchKeyword_ = keyword;
        searchPage_ = 0;
        searchHasMore_ = false;
        searchRows_.clear();
        requestSearch(1);
    }

    Q_INVOKABLE void searchOffset(int offset) {
        if (searchBusy_ || searchPage_ == 0) return;
        if ((offset == -1 && searchPage_ > 1) || (offset == 1 && searchHasMore_)) {
            requestSearch(static_cast<quint32>(searchPage_ + offset));
        }
    }

    bool subtitlesEnabled() const { return subtitlesEnabled_; }
    Q_INVOKABLE void toggleSubtitles() {
        if (currentBvid_.isEmpty() || currentCid_ == 0) return;
        setSubtitlesEnabled(!subtitlesEnabled_);
    }

    Q_INVOKABLE void setSubtitlesEnabled(bool enabled) {
        if (subtitlesEnabled_ == enabled) return;
        subtitlesEnabled_ = enabled;
        if (!currentBvid_.isEmpty()) refreshSubtitles();
        else emit lyricsChanged();
    }

    Q_INVOKABLE void refreshSubtitles() {
        ++lyricRequest_;
        lyricRows_.clear();
        subtitleLanguage_.clear();
        subtitleNeedsLogin_ = false;
        const bool song = !currentKey_.contains(":mv:") &&
            (currentKey_.startsWith("qqmusic:") || currentKey_.startsWith("netease:"));
        subtitlesBusy_ = song || (subtitlesEnabled_ && !currentBvid_.isEmpty() && currentCid_ != 0);
        lyricStatus_ = song ? QStringLiteral("正在读取歌词…")
                            : subtitlesBusy_ ? QStringLiteral("正在读取 B 站字幕…") : QString();
        emit lyricsChanged();
        if (subtitlesBusy_) emit askSubtitles(lyricRequest_, currentKey_, currentBvid_, currentCid_);
    }

    Q_INVOKABLE void beginLogin(const QString& provider = QStringLiteral("bilibili")) {
        if ((provider == "bilibili" && !accountName_.isEmpty()) || loginState_ == QStringLiteral("restoring") || loginState_ == QStringLiteral("committing")) return;
        ++loginAttempt_;
        loginPolling_ = false;
        loginQr_.clear();
        loginError_.clear();
        loginState_ = QStringLiteral("generating");
        emit loginChanged();
        loginProvider_ = provider;
        if (provider == "bilibili") emit askGenerateLogin(loginAttempt_);
        else emit askMusicLogin(provider, loginAttempt_);
    }

    Q_INVOKABLE void pollLogin() {
        if (loginPolling_ || (loginState_ != QStringLiteral("waiting") && loginState_ != QStringLiteral("scanned"))) return;
        loginPolling_ = true;
        if (loginProvider_ == "bilibili") emit askPollLogin(loginAttempt_);
        else emit askMusicPoll(loginAttempt_);
    }

    Q_INVOKABLE void cancelLogin() {
        if (loginState_ == QStringLiteral("restoring") || loginState_ == QStringLiteral("committing")) return;
        emit askCancelLogin(loginAttempt_++);
        loginPolling_ = false;
        loginQr_.clear();
        loginError_.clear();
        loginState_ = QStringLiteral("idle");
        emit loginChanged();
    }

    void checkpointSource() {
        cancelPendingRecovery();
        if (positionTrusted()) emit askSaveSeek(installedSession_, reportedPosition());
    }
    Q_INVOKABLE void signOut(const QString& provider = QStringLiteral("bilibili")) {
        if (currentKey_.startsWith(provider + u':')) checkpointSource();
        if (provider == "bilibili") emit askSignOut();
        else emit askMusicLogout(provider);
    }
    Q_INVOKABLE void configureProvider(const QString& key, const QString& value) {
        if (value == "off" && currentKey_.startsWith(key + u':')) checkpointSource();
        emit askConfigure(key, value);
    }
    Q_INVOKABLE void playLibraryTrack(const QString& key, bool recent) {
        if (busy_ || key.isEmpty()) return;
        cancelPendingRecovery();
        setBusy(true);
        emit askPlayFavorite(key, recent);
    }

    Q_INVOKABLE quint64 loadComments(quint32 page, const QString& root) {
        if (currentBvid_.isEmpty() || page == 0) return 0;
        bool ok = false;
        const quint64 id = root.toULongLong(&ok);
        if (!root.isEmpty() && (!ok || id == 0)) return 0;
        const auto request = ++commentRequest_;
        emit askComments(request, currentBvid_, page, id);
        return request;
    }

    QString currentCid() const { return QString::number(currentCid_); }
    Q_INVOKABLE quint64 inspectParts(const QString& bvid) {
        const auto request = ++partsRequest_;
        emit askParts(request, bvid);
        return request;
    }
    Q_INVOKABLE void playPart(const QString& bvid, const QString& cidText, int page) {
        const auto cid = cidText.toULongLong();
        if (busy_ || bvid.isEmpty() || !cid || page < 1) return;
        if (bvid == currentBvid_ && cid == currentCid_) {
            if (!playIntent_) togglePlay();
            return;
        }
        cancelPendingRecovery();
        if (const auto entry = queueModel_.entryIdForPart(bvid, cid)) {
            setBusy(true);
            setMessage({});
            emit askPlay(entry);
            return;
        }
        playResult(QStringLiteral("https://www.bilibili.com/video/%1?p=%2").arg(bvid).arg(page));
    }
    Q_INVOKABLE void enqueueVideo(const QString& bvid) {
        if (busy_ || bvid.isEmpty()) return;
        setBusy(true);
        setMessage({});
        emit askEnqueueVideo(bvid);
    }

    Q_INVOKABLE void playSongs(const QVariantList& rows) {
        if (busy_) return;
        cancelPendingRecovery();
        setBusy(true);
        setMessage({});
        emit askPlaySongs(rows);
    }

    Q_INVOKABLE void playResult(const QString& bvid) {
        if (busy_ || bvid.isEmpty()) return;
        cancelPendingRecovery();
        setBusy(true);
        setMessage({});
        emit askPlayResult(bvid);
    }

    Q_INVOKABLE void playRow(int row) {
        const quint64 id = queueModel_.entryIdAt(row);
        if (id == 0 || busy_) return;
        cancelPendingRecovery();
        setBusy(true);
        emit askPlay(id);
    }
    Q_INVOKABLE void next() { if (hasNext_ && !busy_) { cancelPendingRecovery(); setBusy(true); emit askNext(); } }
    Q_INVOKABLE void previous() { if (hasPrevious_ && !busy_) { cancelPendingRecovery(); setBusy(true); emit askPrevious(); } }
    /// 手动重试接管自动恢复：取消在途的取源，再从头开始一轮尝试。
    Q_INVOKABLE void retry() { if (session_ != 0 && !busy_) { cancelPendingRecovery(); setBusy(true); emit askRetry(); } }
    Q_INVOKABLE void removeRow(int row) {
        const quint64 id = queueModel_.entryIdAt(row);
        if (id == 0) return;
        if (id == entryId_) cancelPendingRecovery();
        emit askRemove(id);
    }
    Q_INVOKABLE int currentQueueRow() const { return queueModel_.rowForEntry(entryId_); }
    Q_INVOKABLE void removeQueueDuplicates() {
        if (busy_ || queueDuplicateCount_ == 0) return;
        setBusy(true);
        setMessage({});
        emit askRemoveDuplicates();
    }
    Q_INVOKABLE void togglePlay() {
        // 正在报告错误或恢复加载：按钮显示的是播放意图，点击就翻转它。用户此时选择暂停，
        // 恢复完成后保持暂停，不能因为网络恢复又突然出声；不直接操作还在出错/加载中的播放器。
        if (failurePending_ || recovering_) {
            wantPlaying_ = !wantPlaying_;
            updatePlayIntent();
            return;
        }
        // 重启恢复后播放器没有源：底栏「播放」必须让 Rust 重新取源并续播当前条目，
        // 只调本地 play() 对空播放器是无效操作。
        if (!media_->source().isEmpty()) {
            wantPlaying_ = media_->playbackState() != QMediaPlayer::PlayingState;
            if (wantPlaying_) media_->play();
            else media_->pause();
            return;
        }
        if (entryId_ != 0 && !busy_) { setBusy(true); emit askPlay(entryId_); }
    }
    Q_INVOKABLE void seek(qint64 position) {
        // 播放器出错或还在恢复加载：把拖动记为本次要恢复到的位置，就绪后从那里继续。
        if (position < 0) return;
        if (failurePending_ || recovering_) {
            if (failurePending_) {
                // 等失败报告返回，旧 session 可能已被替换。
                pendingSeekMs_ = position;
            } else {
                pendingResumeMs_ = position;
                lastValidPositionMs_ = static_cast<quint64>(position);
                hasValidPosition_ = true;
                emit askSaveSeek(installedSession_, lastValidPositionMs_);
                finishRecovery();
            }
            return;
        }
        media_->setPosition(position);
    }
    QObject* videoPreview() { return &videoPreview_; }
    Q_INVOKABLE void setVideoPreviewActive(bool active) {
        if (previewWanted_ == active) return;
        previewWanted_ = active;
        refreshVideoPreview();
    }
    Q_INVOKABLE void retryVideoPreview() { if (previewWanted_) refreshVideoPreview(); }
    bool canSetPlayOrder() const { return canSetPlayOrder_; }
    Q_INVOKABLE void setPlayOrder(int order) {
        if (!canSetPlayOrder_ || order < 0 || order > 3 || order == playOrder_) return;
        canSetPlayOrder_ = false;
        emit playOrderChanged();
        emit askSetPlayOrder(order);
    }
    Q_INVOKABLE void setVolume(qreal volume) {
        output_.setVolume(static_cast<float>(volume));
        volume_ = static_cast<float>(volume);
        emit askSetVolume(static_cast<float>(volume));
        emit volumeChanged();
    }
    Q_INVOKABLE void saveCurrent(const QString& name) {
        if (!name.trimmed().isEmpty()) emit askSavePlaylist(name.trimmed());
    }
    Q_INVOKABLE void loadList(int row) {
        const qint64 id = playlistModel_.idAt(row);
        if (id != 0) emit askLoadPlaylist(id);
    }
    Q_INVOKABLE void deletePlaylist(qint64 id) {
        if (id > 0) emit askDeletePlaylist(id);
    }
    Q_INVOKABLE void refreshLists() { emit askRefreshPlaylists(); }
    Q_INVOKABLE bool isFavorite(const QString& bvid, const QString& cidText, const QVariantList&, const QVariantMap&) const {
        const auto cid = favoriteCid(bvid, cidText);
        return favoriteIds_.contains(bvid + u':' + cid);
    }

    QString favoriteCid(const QString& bvid, const QString& cid) const {
        if (favoriteIds_.contains(bvid + u':' + cid)) return cid;
        const auto first = firstPartIds_.value(bvid).toString();
        if (!first.isEmpty() && cid == first && favoriteIds_.contains(bvid + QStringLiteral(":0"))) return QStringLiteral("0");
        if (cid == QStringLiteral("0") && !first.isEmpty() && favoriteIds_.contains(bvid + u':' + first)) return first;
        return cid;
    }

    Q_INVOKABLE void toggleFavorite(const QString& bvid, const QString& cidText, const QString& title, const QString& artist, const QString& cover) {
        bool valid = false;
        const auto cid = favoriteCid(bvid, cidText).toULongLong(&valid);
        if (bvid.isEmpty() || !valid) return;
        const auto key = bvid + u':' + QString::number(cid);
        toggleTrackFavorite("bilibili:" + key, title, artist, cover);
    }

    Q_INVOKABLE void toggleTrackFavorite(const QString& trackKey, const QString& title, const QString& artist, const QString& cover) {
        const auto provider = trackKey.section(':', 0, 0);
        const auto sourceId = trackKey.section(':', 1);
        if (sourceId.isEmpty() || (provider != "bilibili" && provider != "qqmusic" && provider != "netease")) return;
        const auto key = provider == "bilibili" ? sourceId : trackKey;
        if (pendingFavorites_.contains(key)) return;
        // Keep the last committed list visible until the worker acknowledges the write.
        pendingFavorites_.insert(key);
        emit askSetFavorite(provider, sourceId, title, artist, cover, !favoriteIds_.contains(key));
    }

    Q_INVOKABLE void playFavorite(const QString& bvid, const QString& cidText) {
        bool valid = false;
        const auto cid = cidText.toULongLong(&valid);
        if (busy_ || bvid.isEmpty() || !valid) return;
        cancelPendingRecovery();
        setBusy(true);
        setMessage({});
        emit askPlayFavorite("bilibili:" + bvid + u':' + QString::number(cid), false);
    }

    Q_INVOKABLE void playAllFavorites() {
        if (busy_ || favoriteRows_.isEmpty()) return;
        cancelPendingRecovery();
        setBusy(true);
        setMessage({});
        emit askPlayAllFavorites();
    }

    void requestWorkerShutdown(QThread* thread) {
        const quint64 session = session_;
        const auto state = media_->playbackState();
        cancelPendingRecovery();
        const bool save = session != 0 && session == installedSession_ && positionTrusted()
            && (state == QMediaPlayer::PlayingState || state == QMediaPlayer::PausedState);
        const auto position = static_cast<quint64>(qMax<qint64>(0, media_->position()));
        auto* worker = worker_;
        if (!QMetaObject::invokeMethod(worker, [worker, thread, save, session, position] {
            if (save) worker->setProgress(session, position);
            thread->quit();
        }, Qt::QueuedConnection)) {
            thread->quit();
        }
    }

signals:
    void displayChanged();
    void favoritesChanged();
    void artistsChanged();
    void playbackRestoredChanged();
    void messageChanged();
    void loadingHintChanged();
    void playIntentChanged();
    void recoveryDurationChanged();
    void stateChanged();
    void busyChanged();
    void navChanged();
    void sessionChanged();
    void mediaChanged();
    void videoPreviewErrorChanged();
    void askResolvePreview(quint64 request, QString bvid, quint64 cid);
    void askPublishPreview(quint64 request, QString bvid, quint64 cid, QString source);
    void askClearPreview();
    void volumeChanged();
    void playOrderChanged();

    void searchChanged();
    void discoveryChanged();
    void askDiscovery(quint64 request, QString seed);
    void askSearch(quint64 request, QString keyword, quint32 page, QString scope);
    void lyricsChanged();
    void askSubtitles(quint64 request, QString key, QString bvid, quint64 cid);
    void loginChanged();
    void askRecent();
    void askProviders();
    void askConfigure(QString key, QString value);
    void sourcesChanged();
    void recentChanged();
    void accountChanged();
    void askMusicLogin(QString provider, quint64 attempt);
    void askMusicPoll(quint64 attempt);
    void askMusicCommit(quint64 attempt);
    void askMusicLogout(QString provider);
    void askCatalog(quint64 request, QString id, QString kind, QString key);
    void catalogReady(quint64 request, QString id, QString kind, QVariantList rows, QString error);
    void askGenerateLogin(quint64 attempt);
    void askPollLogin(quint64 attempt);
    void askCommitLogin(quint64 attempt);
    void askRestoreMusic(QString id);
    void askRestoreLogin();
    void askCancelLogin(quint64 attempt);
    void askSignOut();
    void askComments(quint64 request, QString bvid, quint32 page, quint64 root);
    void commentsAvailable(quint64 request, QVariantList rows, quint64 total, quint32 next, QString error);
    void askParts(quint64 request, QString bvid);
    void askEnqueueVideo(QString bvid);
    void partsAvailable(quint64 request, QVariantMap video, QVariantList rows, QString error);
    void askPlaySongs(QVariantList rows);
    void askPlayResult(QString bvid);
    void askImportLink(QString input);
    void importFinished(bool ok, QString error);
    void askPlay(quint64 entryId);
    void askNext();
    void askPrevious();
    void askRetry();
    void askRemove(quint64 entryId);
    void askRemoveDuplicates();
    void queueDuplicateCountChanged();
    void askReportReady(quint64 session);
    void askReportFailure(quint64 session, int kind, QString reason, quint64 position, quint64 generation);
    void askReportPause(quint64 session, bool paused);
    void askReportEnded(quint64 session, quint64 position, quint64 duration, quint64 generation);
    void askRefreshQueue();
    void askRefreshPlayback();
    void askSavePlaylist(QString name);
    void askLoadPlaylist(qint64 id);
    void askRefreshPlaylists();
    void askDeletePlaylist(qint64 id);
    void askSetFavorite(QString provider, QString sourceId, QString title, QString artist, QString cover, bool favorite);
    void askPlayFavorite(QString key, bool recent);
    void askPlayAllFavorites();
    void askRefreshFavorites();
    void askDiscoverArtists(quint64 generation, QString seed);
    void askSetProgress(quint64 session, quint64 ms);
    void askSaveSeek(quint64 session, quint64 ms);
    void askSetVolume(float volume);
    void askSetPlayOrder(int order);

private:
    void setPreviewError(const QString& error) {
        if (videoPreviewError_ == error) return;
        videoPreviewError_ = error;
        emit videoPreviewErrorChanged();
    }

    void refreshVideoPreview() {
        ++previewRequest_;
        videoPreview_.setSource({});
        emit askClearPreview();
        setPreviewError({});
        if (previewWanted_ && !currentBvid_.isEmpty() && currentCid_ != 0)
            emit askResolvePreview(previewRequest_, currentBvid_, currentCid_);
    }

    void requestSearch(quint32 page) {
        searchBusy_ = true;
        searchError_.clear();
        emit searchChanged();
        emit askSearch(++searchRequest_, searchKeyword_, page, searchScope_);
    }

    /// 此刻的播放位置是否可信：续播 seek 未完成、或正在处理播放器错误（出错后进度会被重置）时不可信。
    bool positionTrusted() const {
        return readyReported_ && !failurePending_ && (pendingResumeMs_ == 0 || resumeApplied_);
    }

    /// 报告失败或播完时使用的位置：有可信采样就用它，否则就是本次加载要恢复到的断点。
    quint64 reportedPosition() const {
        return hasValidPosition_ ? lastValidPositionMs_ : static_cast<quint64>(qMax<qint64>(0, pendingResumeMs_));
    }

    void reportPlayerFailure(QMediaPlayer::Error error, const QString& reason) {
        if (failurePending_ || !installedSession_) return;
        failurePending_ = true;
        if (media_->duration() > 0 && media_->isSeekable()) {
            recoveryDuration_ = media_->duration();
            emit recoveryDurationChanged();
        }
        updatePlayIntent();
        loadingHintTimer_.stop();
        setLoadingHint({});
        recoveryTimer_.stop();
        emit askReportFailure(installedSession_, static_cast<int>(error), reason, reportedPosition(), musea::recovery_generation());
    }

    void connectPlayer(QMediaPlayer* player, quint64 session) {
        const auto publishState = [this, player, session] {
            if (player != media_ || session == 0 || failurePending_) return;
            if (recovering_) {
                finishRecovery();
                return;
            }
            const auto status = player->mediaStatus();
            const auto state = player->playbackState();
            if (!readyReported_) {
                if (status != QMediaPlayer::LoadedMedia && status != QMediaPlayer::BufferingMedia
                    && status != QMediaPlayer::BufferedMedia) return;
                if (state == QMediaPlayer::StoppedState) return;
                readyReported_ = true;
                setLoadingHint({});
                if (state == QMediaPlayer::PlayingState) emit askReportReady(session);
                else emit askReportPause(session, true);
                if (pendingResumeMs_ > 0) maybeApplyResume(player->duration());
            } else if (state != QMediaPlayer::StoppedState) {
                emit askReportPause(session, state == QMediaPlayer::PausedState);
            }
        };
        connect(player, &QMediaPlayer::mediaStatusChanged, this, [this, player, session, publishState](QMediaPlayer::MediaStatus status) {
            if (player != media_ || session == 0) return;
            if (status == QMediaPlayer::EndOfMedia) {
                // 提前断流也可能被播放器当成播完；Rust 会结合代理记录决定是恢复还是推进队列。
                if (!failurePending_) emit askReportEnded(session, reportedPosition(), static_cast<quint64>(qMax<qint64>(0, player->duration())), musea::recovery_generation());
            } else if (!readyReported_) publishState();
        });
        connect(player, &QMediaPlayer::playbackStateChanged, this,
                [this, player, session, publishState](QMediaPlayer::PlaybackState state) {
            if (player != media_ || session == 0) return;
            publishState();
            if (failurePending_ || recovering_ || state != player->playbackState()) return;
            // 播放意图跟随真实状态（媒体键、快捷键等暂停途径也要同步）；恢复时的临时停顿不算，
            // Stopped 多来自播完或出错，也不代表用户想暂停。
            if (state != QMediaPlayer::StoppedState) wantPlaying_ = state == QMediaPlayer::PlayingState;
            updatePlayIntent();
            if (state == QMediaPlayer::PausedState && positionTrusted()) {
                lastValidPositionMs_ = static_cast<quint64>(qMax<qint64>(0, player->position()));
                hasValidPosition_ = true;
                emit askSetProgress(session, lastValidPositionMs_);
            }
        });
        connect(player, &QMediaPlayer::errorOccurred, this, [this, player, session](QMediaPlayer::Error error, const QString& reason) {
            if (player == media_ && error != QMediaPlayer::NoError) reportPlayerFailure(error, reason);
        });
        connect(player, &QMediaPlayer::positionChanged, this, [this, player, session](qint64 position) {
            if (player != media_ || session == 0 || !positionTrusted() || position < 0) return;
            // 正常播放、暂停和用户拖动都更新内存进度；不能取历史最大值，用户可能主动拖回开头。
            lastValidPositionMs_ = static_cast<quint64>(position);
            hasValidPosition_ = true;
            const auto now = progressClock_.elapsed();
            if (now - lastProgressWrite_ < 5000) return;
            lastProgressWrite_ = now;
            emit askSetProgress(session, lastValidPositionMs_);
        });
    }

    void clearRecoveryDuration() {
        if (!recoveryDuration_) return;
        recoveryDuration_ = 0;
        emit recoveryDurationChanged();
    }

    void resetPlayer(quint64 session) {
        auto* previous = media_;
        media_ = new QMediaPlayer(this);
        if (previous) {
            previous->disconnect(this);
            previous->stop();
            previous->setAudioOutput(nullptr);
            previous->deleteLater();
        }
        installedSession_ = session;
        installedSource_.clear();
        readyReported_ = false;
        pendingResumeMs_ = 0;
        resumeApplied_ = false;
        lastProgressWrite_ = progressClock_.elapsed();
        failurePending_ = false;
        recovering_ = false;
        hasValidPosition_ = false;
        lastValidPositionMs_ = 0;
        setLoadingHint({});
        loadingHintTimer_.stop();
        recoveryTimer_.stop();
        if (!session) {
            clearRecoveryDuration();
            pendingSeekMs_.reset();
        }
        updatePlayIntent();
        media_->setAudioOutput(&output_);
        connectPlayer(media_, session);
        videoPreview_.setMaster(media_, session != 0 && currentKey_.contains(":mv:"));
        emit mediaChanged();
    }

    // 自动恢复始终先暂停加载。媒体就绪且断点已应用后，才通知 Engine 结束计时。
    void finishRecovery() {
        if (!recovering_ || failurePending_ || media_->playbackState() == QMediaPlayer::StoppedState) return;
        const auto status = media_->mediaStatus();
        if (status != QMediaPlayer::LoadedMedia && status != QMediaPlayer::BufferingMedia
            && status != QMediaPlayer::BufferedMedia) return;
        if (pendingResumeMs_ > 0) {
            if (!media_->isSeekable() || media_->duration() <= 0 || resumeApplied_) return;
            resumeApplied_ = true;
            media_->setPosition(qMin(pendingResumeMs_, media_->duration() - 1));
            if (failurePending_) return;
        }
        recovering_ = false;
        readyReported_ = true;
        recoveryTimer_.stop();
        clearRecoveryDuration();
        setLoadingHint({});
        emit askReportPause(installedSession_, true);
        if (wantPlaying_) media_->play();
        updatePlayIntent();
    }

    void maybeApplyResume(qint64 duration) {
        if (recovering_) {
            finishRecovery();
            return;
        }
        if (resumeApplied_ || duration <= 0 || !media_->isSeekable()) return;
        resumeApplied_ = true;
        const qint64 target = qMin<qint64>(pendingResumeMs_, duration - 1);
        if (target > 0) media_->setPosition(target);
    }

    /// 用户主动切歌时让进行中的自动恢复立即放弃取源：Worker 串行执行，不能被网络请求拖住。
    void cancelPendingRecovery() { musea::cancel_pending_recovery(); }

    /// 播放意图与按钮图标同步：出错后 Qt 的播放器状态可能仍停在 Playing，不能拿它决定按钮显示什么。
    void updatePlayIntent() {
        const bool intent = failurePending_ || recovering_
            ? wantPlaying_
            : media_ && media_->playbackState() == QMediaPlayer::PlayingState;
        if (playIntent_ == intent) return;
        playIntent_ = intent;
        emit playIntentChanged();
    }

    void setLoadingHint(const QString& hint) {
        if (loadingHint_ == hint) return;
        loadingHint_ = hint;
        emit loadingHintChanged();
    }

    void startLoadingHint(bool recovering) {
        hintRecovering_ = recovering;
        loadingHintTimer_.start();
    }

    void setBusy(bool value) {
        if (busy_ == value) return;
        busy_ = value;
        emit busyChanged();
    }
    void setMessage(const QString& value) {
        if (message_ == value) return;
        message_ = value;
        emit messageChanged();
    }

    void markPlaybackRestored() {
        if (playbackRestored_) return;
        playbackRestored_ = true;
        emit playbackRestoredChanged();
    }

    QString liveCacheTag() const {
        QString tag = biliActive_ ? cacheTags_.value("bilibili").toString() : QString();
        for (const auto& value : providers_) {
            const auto row = value.toMap();
            const auto id = row["id"].toString();
            if (id != "bilibili" && row["enabled"].toBool() && row["signedIn"].toBool() && cacheTags_.contains(id))
                tag += ':' + catalogTag(id);
        }
        return tag.isEmpty() ? QString() : tag + ':' + curatedMode_;
    }
    void clearHome(const QString& id) {
        if (id != "bilibili") {
            for (const auto& kind : {"daily", "recommend", "artists"})
                cache_.removeSection("home-" + id + "-" + kind);
        }
        cache_.removeSection("home-bilibili-home");
        cache_.removeSection("home-bilibili-live");
    }
    void trimStartupCache() {
        QTimer::singleShot(0, this, [this] { cache_.trim(coverThumbnail_, accountAvatar_); });
    }

    void requestRelated(const QString& seed, const QString& title) {
        if (!biliActive_ || seed.isEmpty()) return;
        relatedSeed_ = seed;
        relatedPendingTitle_ = title;
        relatedBusy_ = true;
        emit askDiscovery(++relatedRequest_, seed);
    }

    void applyDiscovery(quint64 request, const QString& seed, const QVariantList& rows, const QString& error) {
        if (!biliActive_ || (seed.isEmpty() && request != discoveryRequest_)) return;
        if (!seed.isEmpty()) {
            if (request != relatedRequest_) return;
            if (!error.isEmpty() || rows.isEmpty()) {
                relatedBusy_ = false;
                return;
            }
            relatedBusy_ = false;
            cachedRelatedSeed_ = seed;
            relatedRows_ = rows;
            relatedTitle_ = relatedPendingTitle_;
            const auto title = relatedTitle_;
            emit discoveryChanged();
            cache_.saveSection(QStringLiteral("related"), {rows, seed, title});
            cache_.prepareSection(rows, [this, request](const QVariantList& local) {
                if (request == relatedRequest_ && !local.isEmpty()) {
                    relatedRows_ = local;
                    emit discoveryChanged();
                }
                trimStartupCache();
            });
            return;
        }
        const bool valid = error.isEmpty() && !rows.isEmpty();
        if (!relatedBusy_) {
            const auto featured = (valid ? rows : discoveryRows_).value(0).toMap();
            if (!currentBvid_.isEmpty()) requestRelated(currentBvid_, title_);
            else if (!favoriteRows_.isEmpty()) {
                const auto favorite = favoriteRows_.last().toMap();
                requestRelated(favorite.value("bvid").toString(), favorite.value("title").toString());
            } else if (history_.contains("lastPlayed")) {
                requestRelated(history_.value("lastPlayed").toString(), history_.value("lastTitle").toString());
            } else requestRelated(featured.value("bvid").toString(), featured.value("title").toString());
        }
        if (!valid) {
            discoveryBusy_ = false;
            discoveryError_ = error.isEmpty() ? QStringLiteral("暂无新的音乐精选") : error;
            emit discoveryChanged();
            return;
        }
        discoveryBusy_ = false;
        const auto starters = toVideoRows(musea::starter_picks());
        QSet<QString> bundledIds;
        for (const auto& row : starters)
            bundledIds.insert(row.toMap().value("bvid").toString());
        QVariantList merged;
        QSet<QString> ids;
        QSet<QString> titles;
        const auto append = [&](const QVariantList& candidates, bool bundled, qsizetype limit) {
            for (const auto& value : candidates) {
                if (merged.size() >= limit) break;
                const auto row = value.toMap();
                const auto id = row.value("bvid").toString();
                const auto title = row.value("title").toString().simplified().toCaseFolded();
                if (id.isEmpty() || title.isEmpty() || bundledIds.contains(id) != bundled
                    || ids.contains(id) || titles.contains(title)) continue;
                ids.insert(id);
                titles.insert(title);
                merged.append(value);
            }
        };
        // Leave room for the bundled catalogue while retaining discoveries across refreshes.
        append(rows, false, 48);
        append(discoveryRows_, false, 48);
        append(discoveryRows_, true, 60);
        append(starters, true, 60);
        discoveryRows_ = merged;
        discoveryError_.clear();
        emit discoveryChanged();
        cache_.saveSection(QStringLiteral("music-picks"), {merged, {}, {}, true});
        cache_.prepareSection(merged, [this, merged](const QVariantList& local) {
            if (!local.isEmpty() && discoveryRows_ == merged) {
                discoveryRows_ = local;
                emit discoveryChanged();
            }
            trimStartupCache();
        });
    }

    void updateCover(const QString& source) {
        if (cover_ == source) return;
        cover_ = source;
        coverThumbnail_ = cache_.localCover(source);
        if (source.isEmpty() || !coverThumbnail_.isEmpty()) return;
        cache_.fetchCover(source, [this, source](const QString& local) {
            if (cover_ == source) {
                coverThumbnail_ = local.isEmpty() ? source : local;
                emit displayChanged();
            }
            trimStartupCache();
        });
    }

    void applyQueue(const QueueResult& r, bool finishAction) {
        if (finishAction) setBusy(false);
        // 失败时保留旧模型与原输入，不清列表、不谎报成功。
        if (!r.ok) { setMessage(r.message); return; }
        if (!r.message.isEmpty()) setMessage(r.message);
        queueModel_.reset(r.rows);
        if (queueDuplicateCount_ != r.duplicateCount) {
            queueDuplicateCount_ = r.duplicateCount;
            emit queueDuplicateCountChanged();
        }
        // 队列增删会改变导航能力（如正在播队尾时追加，「下一首」应变为可用）。
        if (hasNext_ != r.hasNext || hasPrevious_ != r.hasPrevious) {
            hasNext_ = r.hasNext; hasPrevious_ = r.hasPrevious;
            emit navChanged();
        }
        if (r.stop) {
            // 移除当前：显式停播清源，状态与导航回到空闲，不依赖后续回执。
            resetPlayer(0);
            session_ = 0;
            readyReported_ = false;
            if (r.clearCurrent) {
                state_ = QStringLiteral("idle");
                emit stateChanged();
                title_.clear(); artist_.clear(); updateCover({}); currentBvid_.clear(); currentKey_.clear();
                currentCid_ = 0;
                entryId_ = 0;
                refreshSubtitles();
                if (previewWanted_) refreshVideoPreview();
            }
            emit sessionChanged();
            emit displayChanged();
        }
    }

    void applyPlayback(const PlayInfo& info, const QString& error) {
        setBusy(false);
        if (!error.isEmpty()) {
            setMessage(error);
            markPlaybackRestored();
            failurePending_ = false;
            updatePlayIntent();
            return;
        }
        setMessage(info.message);
        if (state_ != info.state) { state_ = info.state; emit stateChanged(); }
        if (hasNext_ != info.hasNext || hasPrevious_ != info.hasPrevious) {
            hasNext_ = info.hasNext; hasPrevious_ = info.hasPrevious;
            emit navChanged();
        }
        if (session_ != info.session || entryId_ != info.entryId) {
            session_ = info.session;
            entryId_ = info.entryId;
            emit sessionChanged();
        }
        const bool sourceChanged = info.key != currentKey_ || info.bvid != currentBvid_ || info.cid != currentCid_;
        currentKey_ = info.key;
        currentBvid_ = info.bvid;
        currentCid_ = info.cid;
        if (info.firstCid != 0 && !info.bvid.isEmpty()) {
            firstPartIds_.insert(info.bvid, QString::number(info.firstCid));
            if (favoriteIds_.contains(info.bvid + QStringLiteral(":0"))) emit askRefreshFavorites();
        }
        title_ = info.title; artist_ = info.artist; updateCover(info.cover);
        if (sourceChanged) {
            refreshSubtitles();
            if (previewWanted_) refreshVideoPreview();
        }
        emit displayChanged();
        markPlaybackRestored();

        if (info.state == "playing" && lastRecentSession_ != info.session) {
            lastRecentSession_ = info.session;
            emit askRecent();
        }
        if (info.state == QStringLiteral("playing") && !info.bvid.isEmpty()) {
            if (history_.value("lastPlayed").toString() != info.bvid) {
                history_.setValue("lastPlayed", info.bvid);
                history_.setValue("lastTitle", info.title);
            }
            if (relatedSeed_ != info.bvid) requestRelated(info.bvid, info.title);
        }

        if (!info.source.isEmpty()) {
            failurePending_ = false;
            // 回执返回的 Loading 快照可能重复；同一会话和地址只安装一次。
            if (installedSession_ == info.session && installedSource_ == info.source) return;
            // 普通加载总是播放；自动恢复沿用用户此前的播放/暂停意图，并先停在断点。
            if (!info.recovering) {
                wantPlaying_ = true;
                clearRecoveryDuration();
            }
            const bool overrideSeek = info.recovering && pendingSeekMs_.has_value();
            const qint64 resume = overrideSeek ? *pendingSeekMs_ : static_cast<qint64>(info.resumeMs);
            if (overrideSeek) emit askSaveSeek(info.session, static_cast<quint64>(resume));
            pendingSeekMs_.reset();
            resetPlayer(info.session);
            recovering_ = info.recovering;
            installedSource_ = info.source;
            pendingResumeMs_ = resume;
            updatePlayIntent();
            if (recovering_ || pendingResumeMs_ > 0) {
                auto* player = media_;
                connect(player, &QMediaPlayer::durationChanged, this, [this, player](qint64 duration) {
                    if (player == media_) maybeApplyResume(duration);
                });
                connect(player, &QMediaPlayer::seekableChanged, this, [this, player](bool seekable) {
                    if (player == media_ && seekable) maybeApplyResume(player->duration());
                });
            }
            if (recovering_) recoveryTimer_.start(static_cast<int>(info.recoveryDeadline.remainingTime()));
            startLoadingHint(info.recovering);
            media_->setSource(QUrl(info.source));
            if (recovering_ || !wantPlaying_) media_->pause();
            else media_->play();
        } else if (info.state == QStringLiteral("failed") || info.state == QStringLiteral("idle")) {
            failurePending_ = false;
            if (pendingSeekMs_ && info.state == QStringLiteral("failed") && installedSession_ == info.session)
                emit askSaveSeek(info.session, static_cast<quint64>(*pendingSeekMs_));
            if (installedSession_ != 0) resetPlayer(0);
            updatePlayIntent();
        }
    }

    QVariantList lyricRows_;
    QString lyricStatus_;
    QString subtitleLanguage_;
    VideoPreview videoPreview_;
    QString videoPreviewError_;
    quint64 previewRequest_ = 0;
    bool previewWanted_ = false;
    quint64 lyricRequest_ = 0;
    quint64 currentCid_ = 0;
    bool subtitlesEnabled_ = false;
    bool subtitlesBusy_ = false;
    bool subtitleNeedsLogin_ = false;
    QVariantMap cacheTags_, cachedHome_;
    QHash<QString, QVariantMap> profiles_;
    quint64 catalogRequest_ = 0;
    QString loginProvider_ = "bilibili";
    QString accountName_, accountAvatar_, loginState_ = QStringLiteral("restoring"), loginQr_, loginError_;
    QString accountAvatarSource_;
    quint64 loginAttempt_ = 0;
    quint64 commentRequest_ = 0, partsRequest_ = 0;
    bool loginPolling_ = false;
    QVariantList discoveryRows_, providers_, recentRows_;
    bool playableOnly_ = true;
    QString preferredNameProvider_, curatedMode_, backup_, currentKey_;
    bool biliActive_ = false;
    quint64 sourceGeneration_ = 0, lastRecentSession_ = 0, discoveryRequest_ = 0, searchRequest_ = 0;
    QVariantList relatedRows_;
    QSettings history_;
    QString cachedRelatedSeed_;
    QString discoveryError_, relatedSeed_, relatedTitle_, relatedPendingTitle_;
    quint64 relatedRequest_ = 0;
    bool relatedBusy_ = false;
    bool discoveryBusy_ = false;
    QVariantList searchRows_;
    QVariantList favoriteRows_;
    QSet<QString> pendingFavorites_;
    QVariantList favoriteIds_;
    QVariantMap firstPartIds_;
    QVariantList artistRows_;
    bool artistRefreshed_ = false;
    QString searchKeyword_, searchError_, searchScope_;
    int searchPage_ = 0;
    bool searchHasMore_ = false;
    bool searchBusy_ = false;
    QueueModel queueModel_;
    quint64 queueDuplicateCount_ = 0;
    PlaylistModel playlistModel_;
    QAudioOutput output_;
    QMediaPlayer* media_ = nullptr;
    StartupCache cache_;
    ListeningLetters listeningLetters_;
    RustWorker* worker_ = nullptr;
    QString currentBvid_, title_, artist_, cover_, coverThumbnail_, message_, state_, loadingHint_;
    bool playIntent_ = false;
    bool playbackRestored_ = false;
    quint64 session_ = 0;
    quint64 entryId_ = 0;
    qint64 pendingResumeMs_ = 0;
    /// 播放器出错、尚未装上新源时用户拖到的位置：恢复或随后的手动重试都从这里继续。
    std::optional<qint64> pendingSeekMs_ = std::nullopt;
    bool resumeApplied_ = false;
    bool readyReported_ = false;
    /// 自动恢复的报告正在处理中：期间忽略播放器的后续事件，播放按钮只记录意图。
    bool failurePending_ = false;
    /// 本次加载来自自动恢复：先停在断点，seek 生效后再继续。
    bool recovering_ = false;
    /// 用户当前的播放/暂停意图，自动恢复后照此执行。
    bool wantPlaying_ = true;
    bool hasValidPosition_ = false;
    quint64 lastValidPositionMs_ = 0;
    QTimer loadingHintTimer_;
    QTimer recoveryTimer_;
    qint64 recoveryDuration_ = 0;
    bool hintRecovering_ = false;
    bool hasNext_ = false;
    bool hasPrevious_ = false;
    qreal volume_ = 0.7;
    int playOrder_ = 0;
    bool canSetPlayOrder_ = false;
    bool busy_ = false;
    quint64 installedSession_ = 0;
    QString installedSource_;
    QElapsedTimer progressClock_;
    qint64 lastProgressWrite_ = 0;
};

} // namespace

int main(int argc, char** argv) {
    qRegisterMetaType<QList<Row>>("QList<Row>");
    qRegisterMetaType<PlayInfo>("PlayInfo");
    qRegisterMetaType<QueueResult>("QueueResult");
    qRegisterMetaType<QList<PlaylistRow>>("QList<PlaylistRow>");

    QGuiApplication app(argc, argv);
    app.setApplicationName(QStringLiteral("Musea"));
    app.setApplicationVersion(QStringLiteral(MUSEA_VERSION));
    app.setApplicationDisplayName(QStringLiteral("幕声 Musea"));
    app.setWindowIcon(QIcon(QStringLiteral(":/musea/icons/musea.png")));
#ifdef Q_OS_LINUX
    app.setDesktopFileName(QStringLiteral("app.musea.player"));
#endif
    QQuickStyle::setStyle(QStringLiteral("Basic"));

#ifdef Q_OS_WIN
    const auto configDir = windowsConfigDir();
    QTemporaryFile probe(QDir(configDir).filePath(".write-test-XXXXXX"));
    if (configDir.isEmpty() || !QDir().mkpath(configDir) || !probe.open()) {
        MessageBoxW(nullptr, L"无法写入幕声数据目录，请检查当前用户的目录权限。", L"Musea", MB_ICONERROR);
        return 1;
    }
    probe.remove();
    const auto dataDir = QDir(configDir).filePath("data");
    const QDir cacheRoot(QDir(configDir).filePath("cache"));
#else
    const auto configDir = QStandardPaths::writableLocation(QStandardPaths::AppConfigLocation);
    const auto dataDir = QDir(QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation)).filePath("data");
    const QDir cacheRoot(QStandardPaths::writableLocation(QStandardPaths::CacheLocation));
#endif
    const QString cacheDir = cacheRoot.filePath("startup-v1");
    // Worker 与线程放堆上：关闭时若取源请求仍在进行（最长 15s），选择放弃等待并
    // 泄漏这两个对象让 OS 回收，而不是阻塞退出或销毁运行中的线程。
    auto* workerThread = new QThread;
    auto* worker = new RustWorker(dataDir);
    worker->moveToThread(workerThread);
    QObject::connect(workerThread, &QThread::finished, worker, &QObject::deleteLater);
    workerThread->start();

    // Match the worker lifetime when shutdown gives up waiting for a request.
    const auto discoverySession = std::make_shared<rust::Box<musea::DiscoverySession>>(musea::new_discovery_session());
    auto* searchThread = new QThread;
    auto* search = new SearchWorker(discoverySession);
    search->moveToThread(searchThread);
    QObject::connect(searchThread, &QThread::finished, search, &QObject::deleteLater);
    searchThread->start();

    // Optional recommendations must not queue ahead of interactive search or subtitles.
    auto* artistThread = new QThread;
    auto* artistWorker = new SearchWorker(discoverySession);
    artistWorker->moveToThread(artistThread);
    QObject::connect(artistThread, &QThread::finished, artistWorker, &QObject::deleteLater);
    artistThread->start();
    Controller controller(worker, search, artistWorker, cacheDir, configDir);
    QMetaObject::invokeMethod(worker, "initialize", Qt::QueuedConnection);

    QVariantMap initialProperties{{QStringLiteral("player"), QVariant::fromValue(&controller)},
                                  {QStringLiteral("configDir"), QUrl::fromLocalFile(configDir)}};
    UpdateChecker updateChecker(app.applicationVersion(), {}, cacheRoot.filePath("updates"));
    initialProperties.insert(QStringLiteral("updates"), QVariant::fromValue(static_cast<QObject*>(&updateChecker)));
    QQmlApplicationEngine engine;
    engine.setInitialProperties(initialProperties);
    engine.loadFromModule(QStringLiteral("Musea"), QStringLiteral("Main"));

    int result = 1;
    if (!engine.rootObjects().isEmpty()) {
#if defined(Q_OS_MACOS) || defined(Q_OS_WIN)
        // CoreText/DirectWrite 原生排版：保留字距调整与亚像素定位，观感对齐系统级应用
        if (auto* quick = qobject_cast<QQuickWindow*>(engine.rootObjects().constFirst()))
            quick->setTextRenderType(QQuickWindow::NativeTextRendering);
#endif
#ifdef Q_OS_MACOS
        if (auto* window = qobject_cast<QWindow*>(engine.rootObjects().constFirst());
            window && QGuiApplication::platformName() == QStringLiteral("cocoa")) {
            integrateMacTitleBar(*window);
        }
#endif
        result = app.exec();
    }
    // 收尾：给 Worker 2 秒收尾时间（排队中的轻量请求可完成）；仍在取源则泄漏并退出，
    // 避免关窗口被最长 15 秒的网络请求卡住。
    const QDeadlineTimer shutdownDeadline(2000);
    searchThread->quit();
    artistThread->quit();
    controller.requestWorkerShutdown(workerThread);
    if (workerThread->wait(shutdownDeadline)) delete workerThread;
    if (searchThread->wait(shutdownDeadline)) delete searchThread;
    if (artistThread->wait(shutdownDeadline)) delete artistThread;
    return result;
}

#include "main.moc"
