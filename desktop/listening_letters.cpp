#include "listening_letters.h"
#include "startup_cache.h"

#include <QDateTime>
#include <QJsonArray>
#include <QJsonDocument>
#include <QNetworkReply>
#include <QRegularExpression>
#include <algorithm>
#include <iterator>
#include <tuple>

namespace {
const auto section = QStringLiteral("netease-letters-v2");
const auto origin = QStringLiteral("https://music.163.com");

struct Recording {
    QString id;
    QString song;
    QString artist;
    QString album;
    QString lyric;
};

const Recording recordings[]{
    {QStringLiteral("108251"), QStringLiteral("当你"), QStringLiteral("林俊杰"), QStringLiteral("她说 概念自选辑"), QStringLiteral("当你的眼睛眯着笑")},
    {QStringLiteral("347230"), QStringLiteral("海阔天空"), QStringLiteral("Beyond"), QStringLiteral("海阔天空"), QStringLiteral("多少次迎着冷眼与嘲笑")},
    {QStringLiteral("167876"), QStringLiteral("有何不可"), QStringLiteral("许嵩"), QStringLiteral("自定义"), QStringLiteral("为你唱这首歌")},
    {QStringLiteral("27808044"), QStringLiteral("丑八怪"), QStringLiteral("薛之谦"), QStringLiteral("意外"), QStringLiteral("能否别把灯打开")},
    {QStringLiteral("25706282"), QStringLiteral("夜空中最亮的星"), QStringLiteral("逃跑计划"), QStringLiteral("世界"), QStringLiteral("每当我找不到存在的意义")},
    {QStringLiteral("185868"), QStringLiteral("不能说的秘密"), QStringLiteral("周杰伦"), QStringLiteral("不能说的秘密 电影原声带"), QStringLiteral("最美的不是下雨天")},
    {QStringLiteral("64093"), QStringLiteral("孤独患者"), QStringLiteral("陈奕迅"), QStringLiteral("？"), QStringLiteral("我不唱声嘶力竭的情歌")},
    {QStringLiteral("287035"), QStringLiteral("遇见"), QStringLiteral("孙燕姿"), QStringLiteral("My Story, Your Song 经典全纪录 (主打精华版)"), QStringLiteral("我遇见谁会有怎样的对白")},
    {QStringLiteral("186016"), QStringLiteral("晴天"), QStringLiteral("周杰伦"), QStringLiteral("叶惠美"), QStringLiteral("故事的小黄花")},
    {QStringLiteral("186001"), QStringLiteral("七里香"), QStringLiteral("周杰伦"), QStringLiteral("七里香"), QStringLiteral("窗外的麻雀")},
    {QStringLiteral("4875306"), QStringLiteral("逍遥叹"), QStringLiteral("胡歌"), QStringLiteral("仙剑奇侠传 电视原声带"), QStringLiteral("笑谈词穷古痴今狂")},
    {QStringLiteral("187937"), QStringLiteral("小城大事 (live)"), QStringLiteral("张学友"), QStringLiteral("活出生命Live演唱会"), QStringLiteral("吻下来豁出去")},
    {QStringLiteral("187911"), QStringLiteral("约定 (live)"), QStringLiteral("张学友"), QStringLiteral("活出生命Live演唱会"), QStringLiteral("还记得当天旅馆的门牌")},
    {QStringLiteral("64634"), QStringLiteral("一丝不挂"), QStringLiteral("陈奕迅"), QStringLiteral("Time Flies"), QStringLiteral("不聚不散只等你给另一对手擒获")},
    {QStringLiteral("65538"), QStringLiteral("好久不见"), QStringLiteral("陈奕迅"), QStringLiteral("认了吧"), QStringLiteral("你会不会忽然的出现")},
    {QStringLiteral("28815250"), QStringLiteral("平凡之路"), QStringLiteral("朴树"), QStringLiteral("猎户星座"), QStringLiteral("我曾经跨过山和大海")},
    {QStringLiteral("1330348068"), QStringLiteral("起风了"), QStringLiteral("冯沁苑(买辣椒也用券)"), QStringLiteral("起风了"), QStringLiteral("我曾难自拔于世界之大")},
};

// Comments checked against the matching recordings, including descriptions of a live
// interpretation and listening experiences that don't quote the title verbatim.
const std::pair<QLatin1StringView, qint64> reviewedComments[]{
    {QLatin1StringView("25706282"), 44588070},
    {QLatin1StringView("186016"), 10093807},
    {QLatin1StringView("187937"), 9302712},
    {QLatin1StringView("187911"), 13335487},
    {QLatin1StringView("28815250"), 10593578},
};

bool matchesRecording(const QJsonObject& song, const Recording& expected) {
    const auto artists = song.value("artists").toArray();
    return QString::number(song.value("id").toInteger()) == expected.id
        && song.value("name").toString() == expected.song
        && artists.size() == 1 && artists.first().toObject().value("name").toString() == expected.artist
        && song.value("album").toObject().value("name").toString() == expected.album;
}

bool discussesRecording(const QString& excerpt, const Recording& recording, qint64 commentId) {
    static const QRegularExpression music(QStringLiteral(
        "副歌|歌词|旋律|编曲|唱腔|前奏|尾奏|间奏|和声|吉他|鼓点|高音|低音|转调|合唱|唱到|唱完|唱出|伴奏"));
    static const QRegularExpression reject(QStringLiteral(
        "翻唱|原唱|[Vv]er\\.|版本|抄袭|求赞|互赞|打卡|加群|抽奖|曾用名|段子|[Kk][Tt][Vv]|踹|https?://|@[\\w]"));
    if (excerpt.size() < 24 || excerpt.size() > 140) return false;
    if (std::any_of(std::begin(reviewedComments), std::end(reviewedComments), [&](const auto& reviewed) {
            return recording.id == reviewed.first && commentId == reviewed.second;
        })) return true;
    if (reject.match(excerpt).hasMatch()
        || !music.match(excerpt).hasMatch())
        return false;

    const auto title = recording.song.section(QStringLiteral(" ("), 0, 0);
    const bool namesSong = excerpt.contains(QStringLiteral("《") + title + QStringLiteral("》"))
        || (title.size() >= 4 && excerpt.contains(title))
        || (excerpt.contains(recording.artist) && excerpt.contains(title));
    const bool referencesLyrics = excerpt.contains(recording.lyric);
    if (title != recording.song)
        return (namesSong || referencesLyrics) && excerpt.contains(recording.artist)
            && excerpt.contains(QStringLiteral("现场"));
    return namesSong || referencesLyrics;
}
}

ListeningLetters::ListeningLetters(StartupCache& cache) : cache_(cache) {
    timer_.setSingleShot(true);
    connect(&timer_, &QTimer::timeout, this, &ListeningLetters::refresh);
}

void ListeningLetters::setEnabled(bool enabled) {
    if (enabled_ == enabled) return;
    enabled_ = enabled;
    ++generation_;
    if (!enabled) {
        timer_.stop();
        pending_.clear();
        rows_.clear();
        current_.clear();
        for (auto* reply : network_.findChildren<QNetworkReply*>()) reply->abort();
        emit changed();
        return;
    }
    const auto cached = cache_.loadSection(section);
    rows_ = cached.rows;
    advance();
    bool valid = false;
    const auto lastRefresh = cached.seed.toLongLong(&valid);
    const auto age = QDateTime::currentSecsSinceEpoch() - lastRefresh;
    constexpr auto day = 24 * 60 * 60;
    timer_.start(valid && age >= 0 && age < day && rows_.size() >= 4 ? (day - age) * 1000 : 100);
}

void ListeningLetters::advance() {
    qsizetype selected = -1;
    const auto currentId = current_.value("id");
    const auto currentSong = current_.value("songId");
    const auto currentArtist = current_.value("artist");
    const auto rank = [&](const QVariantMap& row) {
        const auto seen = row.value("seen").toLongLong();
        return std::make_tuple(seen != 0, row.value("songId") == currentSong,
                               row.value("artist") == currentArtist, seen);
    };
    for (qsizetype index = 0; index < rows_.size(); ++index) {
        const auto row = rows_[index].toMap();
        if (row.value("id") == currentId) continue;
        if (selected < 0 || rank(row) < rank(rows_[selected].toMap())) selected = index;
    }
    if (selected < 0) return;

    current_ = rows_[selected].toMap();
    current_.insert("seen", QDateTime::currentMSecsSinceEpoch());
    rows_[selected] = current_;
    save();
    emit changed();
}

void ListeningLetters::save() const {
    auto cached = cache_.loadSection(section);
    cached.rows = rows_;
    cache_.saveSection(section, cached);
}

void ListeningLetters::refresh() {
    QStringList ids;
    for (const auto& recording : recordings) ids.append(recording.id);
    failed_ = false;
    request(QStringLiteral("/api/song/detail/?ids=%5B") + ids.join(',') + QStringLiteral("%5D"),
            [this](const QJsonObject& result) {
        const auto songs = result.value("songs").toArray();
        for (qsizetype index = 0; index < std::size(recordings); ++index) {
            const auto& expected = recordings[index];
            if (std::any_of(songs.begin(), songs.end(), [&](const QJsonValue& song) {
                    return matchesRecording(song.toObject(), expected);
                }))
                pending_.append(index);
        }
        failed_ = pending_.isEmpty();
        fetchNext();
    });
}

void ListeningLetters::fetchNext() {
    if (pending_.isEmpty()) {
        if (!failed_)
            cache_.saveSection(section, {rows_, QString::number(QDateTime::currentSecsSinceEpoch()), {}, true});
        timer_.start((failed_ ? 1 : 24) * 60 * 60 * 1000);
        return;
    }

    const auto index = pending_.takeFirst();
    const auto& song = recordings[index];
    request(QStringLiteral("/api/v1/resource/comments/R_SO_4_") + song.id + QStringLiteral("?limit=1"),
            [this, index](const QJsonObject& result) {
        const auto& recording = recordings[index];
        const auto hot = result.value("hotComments");
        failed_ |= result.value("code").toInt() != 200;
        const auto before = rows_.size();
        int accepted = 0;
        for (const auto& item : hot.toArray()) {
            const auto comment = item.toObject();
            const auto commentId = comment.value("commentId").toInteger();
            const auto excerpt = comment.value("content").toString().simplified();
            if (commentId <= 0 || comment.value("likedCount").toInt() <= 0
                || !discussesRecording(excerpt, recording, commentId)) continue;
            const auto id = recording.id + ':' + QString::number(commentId);
            const auto found = std::find_if(rows_.begin(), rows_.end(), [&](const QVariant& value) {
                const auto row = value.toMap();
                return row.value("id").toString() == id || row.value("excerpt").toString() == excerpt;
            });
            if (found == rows_.end()) {
                rows_.append(QVariantMap{{"id", id}, {"songId", recording.id}, {"song", recording.song},
                                         {"artist", recording.artist}, {"album", recording.album}, {"excerpt", excerpt}});
            }
            if (++accepted == 3) break;
        }
        if (rows_.size() != before) {
            // Keep the newest accepted batch and any older letters not evicted by the cache limit.
            while (rows_.size() > 32) {
                const auto removable = std::find_if(rows_.begin(), rows_.end(), [&](const QVariant& row) {
                    return row.toMap().value("id") != current_.value("id");
                });
                rows_.erase(removable);
            }
            if (current_.isEmpty()) advance();
            else {
                save();
                emit changed();
            }
        }
        QTimer::singleShot(1000, this, [this, generation = generation_] { if (enabled_ && generation == generation_) fetchNext(); });
    });
}

void ListeningLetters::request(const QString& path, std::function<void(QJsonObject)> complete) {
    QNetworkRequest request{QUrl(origin + path)};
    request.setRawHeader("Referer", "https://music.163.com/");
    request.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::ManualRedirectPolicy);
    auto* reply = network_.get(request);
    QTimer::singleShot(8000, reply, [reply] { if (reply->isRunning()) reply->abort(); });
    connect(reply, &QNetworkReply::finished, this, [this, generation = generation_, reply, complete = std::move(complete)] {
        const auto result = reply->error() == QNetworkReply::NoError
            ? QJsonDocument::fromJson(reply->readAll()).object() : QJsonObject{};
        reply->deleteLater();
        if (enabled_ && generation == generation_) complete(result);
    });
}
