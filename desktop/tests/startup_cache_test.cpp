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
                       QStringLiteral("https://i0.hdslb.com/last-track.jpg"),
                       QStringLiteral("https://i0.hdslb.com/missing.jpg")};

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
        const auto daily = cache.loadSection("home-qqmusic-daily");
        check(daily.seed == "account-a" && daily.rows.size() == 1, "music cache survives restart");
        check(QUrl(daily.rows.first().toMap()["cover"].toString()).isLocalFile(), "music artwork pinned across trim");
        const auto ranking = cache.loadSection(QStringLiteral("music-picks"));
        const auto related = cache.loadSection(QStringLiteral("related"));
        check(ranking.live && ranking.rows.size() == 2, "restore last complete ranking in a fresh process");
        check(related.rows.size() == 1 && related.seed == QStringLiteral("BV1na4y1V7so"), "restore related section and seed");
        for (const auto& value : ranking.rows) {
            const QUrl location(value.toMap().value("cover").toString());
            check(location.isLocalFile() && !QImage(location.toLocalFile()).isNull(), "ranking uses a readable local image");
        }
        const auto partial = cache.loadSection(QStringLiteral("partial"));
        const auto letters = cache.loadSection(QStringLiteral("netease-letters-v2"));
        check(letters.rows.size() == 1 && letters.seed == QStringLiteral("1730000000"),
              "restore listening letters and refresh time in a fresh process");
        check(letters.rows.first().toMap().value("seen").toLongLong() == 1730000000123LL,
              "restore the time a letter was last read");
        check(partial.live && partial.rows.size() == 2, "restore metadata even when a thumbnail is missing");
        check(partial.rows.at(1).toMap() == row(urls[3]), "preserve the missing thumbnail's original URL and metadata");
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
        for (qsizetype index = 0; index < 3; ++index) seedThumbnail(path, urls[index]);
        const QVariantList ranking{row(urls[0]), row(urls[1])};
        check(cache.saveSection(QStringLiteral("music-picks"), {ranking, {}, {}, true}), "publish complete shortlist");
        check(cache.saveSection(QStringLiteral("related"), {{row(urls[1])}, QStringLiteral("BV1na4y1V7so"), QStringLiteral("Fixture")}), "publish related block");
        const QVariantList incomplete{row(urls[0]), row(urls[3])};
        const QString partial = QStringLiteral("partial");
        check(cache.localCover(urls[3]).isEmpty(), "fixture starts without a supported remote thumbnail");
        check(cache.saveSection(partial, {incomplete, {}, {}, true}), "persist metadata despite a missing cover");
        const QVariantList invalid{QVariantMap{{"cover", urls[3]}}};
        check(!cache.saveSection(partial, {invalid, {}, {}, true}), "reject invalid metadata without replacing the snapshot");
        bool completed = false;
        cache.prepareSection(invalid, [&](const QVariantList& prepared) {
            check(prepared.isEmpty(), "reject invalid rows before prefetching");
            completed = true;
        });
        check(completed, "invalid rows complete without going to the network");
        const auto disallowed = row(QStringLiteral("https://example.invalid/unavailable.jpg"));
        completed = false;
        cache.prepareSection({row(urls[0]), disallowed, row({})}, [&](const QVariantList& prepared) {
            check(prepared.size() == 3 && prepared.at(1).toMap() == disallowed && prepared.at(2).toMap() == row({}),
                  "coverless rows and non-prefetchable URLs do not invalidate the section");
            check(QUrl(prepared.first().toMap().value("cover").toString()).isLocalFile(), "reuse the available thumbnail");
            completed = true;
        });
        check(completed, "rows with no eligible misses complete without going to the network");
        const QVariantList artists{QVariantMap{{"name", "Fixture artist"}, {"tag", "Fixture tag"}}};
        const QVariantList letters{QVariantMap{{"id", "1:2"}, {"songId", "1"}, {"song", "Fixture song"},
                                               {"artist", "Fixture artist"}, {"album", "Fixture album"},
                                               {"excerpt", "Fixture excerpt"}, {"seen", 1730000000123LL}}};
        const auto letterSection = QStringLiteral("netease-letters-v2");
        check(cache.saveSection(letterSection, {letters, QStringLiteral("1730000000"), {}, true}),
              "persist a letter without video fields");
        check(!cache.saveSection(letterSection, {artists, {}, {}, true}),
              "reject an incomplete letter without overwriting the last valid snapshot");
        check(cache.saveSection(QStringLiteral("artists"), {artists, {}, {}, true}), "persist an artist without video fields");
        check(cache.loadSection(QStringLiteral("artists")).rows == artists, "restore artist rows");
        for (int i = 0; i < 60; ++i) seedThumbnail(path, QStringLiteral("https://i0.hdslb.com/old-%1.jpg").arg(i));
        const QString musicCover = "https://y.gtimg.cn/music/photo_new/fixture.jpg";
        seedThumbnail(path, musicCover);
        const QVariantList daily{QVariantMap{{"provider","qqmusic"},{"id","42"},{"key","qqmusic:42"},
            {"title","Test"},{"author","Artist"},{"cover",musicCover}}};
        check(cache.saveSection("home-qqmusic-daily", {daily,"account-a",{},true}), "cache music without a BV number");
        check(!cache.saveSection("home-qqmusic-daily", {{}, "account-a",{},true}), "empty result keeps old daily");
        check(cache.localCover("https://y.gtimg.cn.example.com/invalid.jpg").isEmpty(), "reject unrelated CDN hosts");
        cache.trim(cache.localCover(urls[2]));
        check(QDir(path).entryList({QStringLiteral("*.jpg")}, QDir::Files).size() == 52, "bound other thumbnails and pin visible covers");
    }
    const int code = QProcess::execute(app.applicationFilePath(), {path});
    check(code == 0, "reopen original snapshot and artwork in a separate process");
    qInfo("Startup cache verified with a fresh process and local-only fixture.");
}
