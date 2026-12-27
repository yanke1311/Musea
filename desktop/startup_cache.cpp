#include "startup_cache.h"

#include <QBuffer>
#include <QCryptographicHash>
#include <QFile>
#include <QFileInfo>
#include <QFutureWatcher>
#include <QImageReader>
#include <QJsonDocument>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QSaveFile>
#include <QSet>
#include <QTimer>
#include <QUrl>
#include <QtConcurrent/QtConcurrentRun>
#include <memory>

namespace {
constexpr qsizetype maxImageBytes = 4 * 1024 * 1024;
constexpr qsizetype maxManifestBytes = 128 * 1024;
constexpr qsizetype maxRows = 64;

QUrl coverUrl(const QString& source) {
    QUrl url(source.startsWith(QStringLiteral("//")) ? QStringLiteral("https:") + source : source, QUrl::StrictMode);
    if (url.scheme() == QStringLiteral("http")) url.setScheme(QStringLiteral("https"));
    if (!url.isValid() || url.scheme() != QStringLiteral("https") || !url.userInfo().isEmpty()
        || (url.port() != -1 && url.port() != 443) || url.path().isEmpty()) return {};
    const auto host = url.host();
    if (!host.endsWith(".hdslb.com") && !host.endsWith(".gtimg.cn") && !host.endsWith(".qpic.cn")
        && !host.endsWith(".music.126.net") && !host.endsWith(".music.163.com")
        && !host.endsWith(".qlogo.cn") && !host.endsWith(".y.qq.com")) return {};
    url.setFragment({});
    return url;
}

bool validArtistRows(const QVariantList& rows) {
    if (rows.isEmpty() || rows.size() > maxRows) return false;
    for (const auto& value : rows) {
        const auto row = value.toMap();
        if (row.value(QStringLiteral("name")).toString().trimmed().isEmpty()
            || row.value(QStringLiteral("tag")).toString().trimmed().isEmpty()) return false;
    }
    return true;
}

bool validLetterRows(const QVariantList& rows) {
    if (rows.isEmpty() || rows.size() > maxRows) return false;
    for (const auto& value : rows) {
        const auto row = value.toMap();
        for (const auto* field : {"id", "songId", "song", "artist", "album", "excerpt"})
            if (row.value(QLatin1StringView(field)).toString().trimmed().isEmpty()) return false;
    }
    return true;
}

bool writeThumbnail(const QString& path, const QByteArray& bytes) {
    QBuffer buffer;
    buffer.setData(bytes);
    if (!buffer.open(QIODevice::ReadOnly)) return false;
    QImageReader reader(&buffer);
    const auto format = reader.format();
    if (format != "jpeg" && format != "png" && format != "webp") return false;
    const QSize size = reader.size();
    if (size.isEmpty() || qint64(size.width()) * size.height() > 12'000'000) return false;
    reader.setAutoTransform(true);
    if (size.width() > 480 || size.height() > 480) reader.setScaledSize(size.scaled(480, 480, Qt::KeepAspectRatio));
    const QImage image = reader.read();
    if (image.isNull()) return false;
    QSaveFile output(path);
    return output.open(QIODevice::WriteOnly) && image.save(&output, "JPEG", 86) && output.commit();
}
}

StartupCache::StartupCache(const QString& path) : dir_(path) {
    dir_.mkpath(QStringLiteral("."));
}

QString StartupCache::coverPath(const QString& source) const {
    const auto url = coverUrl(source);
    if (url.isEmpty()) return {};
    const auto hash = QCryptographicHash::hash(url.toEncoded(), QCryptographicHash::Sha256).toHex();
    return dir_.filePath(QString::fromLatin1(hash) + QStringLiteral(".jpg"));
}

QString StartupCache::localCover(const QString& source) const {
    const QFileInfo file(coverPath(source));
    return file.isFile() && file.size() > 0 ? QUrl::fromLocalFile(file.filePath()).toString() : QString();
}

void StartupCache::fetchCover(const QString& source, std::function<void(QString)> complete) {
    const QString local = localCover(source);
    const QString path = coverPath(source);
    if (!local.isEmpty() || path.isEmpty()) {
        complete(local);
        return;
    }
    auto& callbacks = pending_[path];
    callbacks.append(std::move(complete));
    if (callbacks.size() > 1) return;

    QNetworkRequest request(coverUrl(source));
    request.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::ManualRedirectPolicy);
    if (request.url().host().endsWith(".hdslb.com"))
        request.setRawHeader("Referer", "https://www.bilibili.com/");
    auto* reply = network_.get(request);
    reply->setReadBufferSize(maxImageBytes + 1);
    // A full shelf shares each CDN connection pool, including requests waiting for a slot.
    QTimer::singleShot(12000, reply, [reply] { if (reply->isRunning()) reply->abort(); });
    auto bytes = std::make_shared<QByteArray>();
    connect(reply, &QNetworkReply::readyRead, this, [reply, bytes] {
        bytes->append(reply->read(maxImageBytes + 1 - bytes->size()));
        if (bytes->size() > maxImageBytes) reply->abort();
    });
    connect(reply, &QNetworkReply::finished, this, [this, reply, path, bytes] {
        const auto status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
        const bool ok = reply->error() == QNetworkReply::NoError && status >= 200 && status < 300;
        if (ok) bytes->append(reply->read(maxImageBytes + 1 - bytes->size()));
        reply->deleteLater();
        if (!ok || bytes->isEmpty() || bytes->size() > maxImageBytes) {
            finishCover(path, false);
            return;
        }
        auto* watcher = new QFutureWatcher<bool>(this);
        connect(watcher, &QFutureWatcher<bool>::finished, this, [this, watcher, path] {
            const bool saved = watcher->result();
            watcher->deleteLater();
            finishCover(path, saved);
        });
        watcher->setFuture(QtConcurrent::run(writeThumbnail, path, std::move(*bytes)));
    });
}

void StartupCache::finishCover(const QString& path, bool saved) {
    const auto callbacks = pending_.take(path);
    const QString local = saved ? QUrl::fromLocalFile(path).toString() : QString();
    for (const auto& callback : callbacks) callback(local);
}

QVariantList StartupCache::withLocalCovers(const QVariantList& rows) const {
    if (rows.isEmpty() || rows.size() > maxRows) return {};
    QVariantList prepared;
    prepared.reserve(rows.size());
    for (const auto& value : rows) {
        auto row = value.toMap();
        const auto provider = row.value("provider").toString();
        const bool music = provider == "qqmusic" || provider == "netease";
        if (row.value("title").toString().isEmpty() || (!music && row.value("bvid").toString().isEmpty())) return {};
        const auto source = row.value(QStringLiteral("cover")).toString();
        if (!source.isEmpty()) {
            const auto local = localCover(source);
            if (!local.isEmpty()) {
                if (music) row.insert("originalCover", source);
                row.insert(QStringLiteral("cover"), local);
            } else if (music && coverUrl(source).isEmpty()) row.insert(QStringLiteral("cover"), QString());
        }
        prepared.append(row);
    }
    return prepared;
}

StartupCache::Section StartupCache::loadSection(const QString& name) const {
    QFile file(dir_.filePath(name + QStringLiteral(".json")));
    if (!file.open(QIODevice::ReadOnly) || file.size() > maxManifestBytes) return {};
    const auto data = QJsonDocument::fromJson(file.read(maxManifestBytes)).toVariant().toMap();
    const auto rows = data.value(QStringLiteral("rows")).toList();
    QVariantList prepared;
    if (name == QStringLiteral("artists")) {
        if (validArtistRows(rows)) prepared = rows;
    } else if (name == QStringLiteral("netease-letters-v2")) {
        if (validLetterRows(rows)) prepared = rows;
    } else {
        prepared = withLocalCovers(rows);
    }
    return {prepared,
        data.value(QStringLiteral("seed")).toString(),
        data.value(QStringLiteral("title")).toString(), data.value(QStringLiteral("live")).toBool()};
}

bool StartupCache::saveSection(const QString& name, const Section& section) const {
    if (name == QStringLiteral("artists")) {
        if (!validArtistRows(section.rows)) return false;
    } else if (name == QStringLiteral("netease-letters-v2")) {
        if (!validLetterRows(section.rows)) return false;
    } else if (withLocalCovers(section.rows).isEmpty()) return false;
    const QVariantMap data{{QStringLiteral("rows"), section.rows}, {QStringLiteral("seed"), section.seed},
        {QStringLiteral("title"), section.title}, {QStringLiteral("live"), section.live}};
    const auto bytes = QJsonDocument::fromVariant(data).toJson(QJsonDocument::Compact);
    if (bytes.size() > maxManifestBytes) return false;
    QSaveFile file(dir_.filePath(name + QStringLiteral(".json")));
    return file.open(QIODevice::WriteOnly) && file.write(bytes) == bytes.size() && file.commit();
}

void StartupCache::removeSection(const QString& name) const {
    QFile::remove(dir_.filePath(name + ".json"));
}

void StartupCache::prepareSection(const QVariantList& rows, std::function<void(QVariantList)> complete) {
    const auto prepared = withLocalCovers(rows);
    if (prepared.isEmpty()) {
        complete({});
        return;
    }
    QSet<QString> covers;
    for (const auto& value : prepared) {
        const auto source = value.toMap().value(QStringLiteral("cover")).toString();
        if (!coverUrl(source).isEmpty()) covers.insert(source);
    }
    if (covers.isEmpty()) {
        complete(prepared);
        return;
    }
    auto remaining = std::make_shared<qsizetype>(covers.size());
    for (const auto& cover : covers) {
        fetchCover(cover, [this, rows, remaining, complete](const QString&) {
            if (--*remaining == 0) complete(withLocalCovers(rows));
        });
    }
}

void StartupCache::trim(const QString& currentCover, const QString& accountAvatar) const {
    if (!pending_.isEmpty()) return;
    QSet<QString> pinned{QUrl(currentCover).toLocalFile(), QUrl(accountAvatar).toLocalFile()};
    QStringList sections{"music-picks","related"};
    for (const auto& file : dir_.entryInfoList({"home-*.json"}, QDir::Files))
        sections.append(file.completeBaseName());
    for (const auto& name : sections) {
        for (const auto& row : loadSection(name).rows)
            pinned.insert(QUrl(row.toMap().value(QStringLiteral("cover")).toString()).toLocalFile());
    }
    qsizetype recent = 0;
    for (const auto& image : dir_.entryInfoList({QStringLiteral("*.jpg")}, QDir::Files, QDir::Time)) {
        if (pinned.contains(image.filePath())) continue;
        if (++recent > 48) QFile::remove(image.filePath());
    }
}
