#include "../startup_cache.h"

#include <QCoreApplication>
#include <QCryptographicHash>
#include <QImage>
#include <QProcess>
#include <QTemporaryDir>
#include <QUrl>

namespace {
const QStringList urls{QStringLiteral("https://i0.hdslb.com/rank-1.jpg"),
                       QStringLiteral("https://i0.hdslb.com/rank-2.jpg"),
                       QStringLiteral("https://i0.hdslb.com/last-track.jpg")};

void check(bool condition, const char* message) {
    if (!condition) qFatal("%s", message);
}

QVariantMap row(const QString& url) {
    return {{"bvid", "BV1na4y1V7so"}, {"title", "Fixture"}, {"cover", url}};
}

void seedThumbnail(const QString& dir, const QString& url) {
    const auto hash = QCryptographicHash::hash(QUrl(url).toEncoded(), QCryptographicHash::Sha256).toHex();
    QImage image(20, 20, QImage::Format_RGB32);
    image.fill(Qt::green);
    check(image.save(QDir(dir).filePath(QString::fromLatin1(hash) + QStringLiteral(".jpg"))), "write fixture thumbnail");
}
}

int main(int argc, char** argv) {
    QCoreApplication app(argc, argv);
    if (app.arguments().size() == 2) {
        StartupCache cache(app.arguments().at(1));
        const auto ranking = cache.loadSection(QStringLiteral("music-picks"));
        const auto related = cache.loadSection(QStringLiteral("related"));
        check(ranking.live && ranking.rows.size() == 2, "restore last complete ranking in a fresh process");
        check(related.rows.size() == 1 && related.seed == QStringLiteral("BV1na4y1V7so"), "restore related section and seed");
        for (const auto& value : ranking.rows) {
            const QUrl location(value.toMap().value("cover").toString());
            check(location.isLocalFile() && !QImage(location.toLocalFile()).isNull(), "ranking uses a readable local image");
        }
        bool immediately = false;
        cache.fetchCover(urls[2], [&](const QString& local) {
            check(!QImage(QUrl(local).toLocalFile()).isNull(), "restore last track image from disk");
            immediately = true;
        });
        check(immediately, "a cached last track completes before any network event");
        return 0;
    }

    QTemporaryDir temp;
    check(temp.isValid(), "create isolated cache directory");
    const QString path = temp.path();
    {
        StartupCache cache(path);
        for (const auto& url : urls) seedThumbnail(path, url);
        const QVariantList ranking{row(urls[0]), row(urls[1])};
        check(cache.saveSection(QStringLiteral("music-picks"), {ranking, {}, {}, true}), "publish complete shortlist");
        check(cache.saveSection(QStringLiteral("related"), {{row(urls[1])}, QStringLiteral("BV1na4y1V7so"), QStringLiteral("Fixture")}), "publish related block");
        const QVariantList incomplete{row(urls[0]), row(QStringLiteral("https://example.invalid/unavailable.jpg"))};
        bool rejected = false;
        cache.prepareSection(incomplete, [&](const QVariantList& local) { rejected = local.isEmpty(); });
        check(rejected, "reject refresh with an unavailable nonempty cover");
        check(!cache.saveSection(QStringLiteral("music-picks"), {incomplete, {}, {}, true}), "incomplete refresh cannot replace saved shortlist");
        for (int i = 0; i < 60; ++i) seedThumbnail(path, QStringLiteral("https://i0.hdslb.com/old-%1.jpg").arg(i));
        cache.trim(cache.localCover(urls[2]));
        check(QDir(path).entryList({QStringLiteral("*.jpg")}, QDir::Files).size() == 51, "bound other thumbnails and pin visible covers");
    }
    const int code = QProcess::execute(app.applicationFilePath(), {path});
    check(code == 0, "reopen original snapshot and artwork in a separate process");
    qInfo("Startup cache verified with a fresh process and local-only fixture.");
}
