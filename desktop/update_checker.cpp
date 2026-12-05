#include "update_checker.h"

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QSysInfo>
#include <QTimer>
#include <QVersionNumber>

namespace {
constexpr auto releasePage = "https://github.com/yanke1311/Musea/releases/tag/";
}

UpdateChecker::UpdateChecker(const QString& currentVersion, const QUrl& endpoint)
    : currentVersion_(currentVersion), endpoint_(endpoint) {}

void UpdateChecker::check() {
    if (checking_) return;
    checking_ = true;
    status_ = QStringLiteral("正在检查更新…");
    releaseNotes_.clear();
    releaseUrl_.clear();
    emit statusChanged();

    QNetworkRequest request(endpoint_);
    request.setRawHeader("Accept", "application/vnd.github+json");
    request.setRawHeader("User-Agent", "Musea/" + currentVersion_.toLatin1());
    request.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::SameOriginRedirectPolicy);
    auto* reply = network_.get(request);
    QTimer::singleShot(12000, reply, [reply] {
        if (reply->isRunning()) reply->abort();
    });
    connect(reply, &QNetworkReply::finished, this, [this, reply] {
        reply->deleteLater();
        handleReply(reply);
    });
}

void UpdateChecker::handleReply(QNetworkReply* reply) {
    const auto httpStatus = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
    if (httpStatus == 404) {
        finish(QStringLiteral("暂时没有可查询的公开正式版本。"));
        return;
    }
    if (reply->error() != QNetworkReply::NoError || httpStatus != 200) {
        finish(QStringLiteral("无法连接 GitHub 检查更新，请稍后重试。"));
        return;
    }

    const auto release = QJsonDocument::fromJson(reply->readAll()).object();
    const auto tag = release.value(QStringLiteral("tag_name")).toString();
    const auto versionText = tag.mid(1);
    const auto version = QVersionNumber::fromString(versionText);
    if (release.value(QStringLiteral("draft")).toBool(true)
        || release.value(QStringLiteral("prerelease")).toBool(true)
        || !tag.startsWith(QLatin1Char('v')) || version.segmentCount() != 3 || version.toString() != versionText) {
        finish(QStringLiteral("无法识别 GitHub 返回的正式版本。"));
        return;
    }
    if (version <= QVersionNumber::fromString(currentVersion_)) {
        finish(QStringLiteral("当前已是最新版本。"));
        return;
    }

    // 与打包产物命名对齐（packaging/）：按当前平台匹配安装包资产。
    QString installer;
#if defined(Q_OS_WIN)
    installer = QStringLiteral("Musea-%1-windows-x64-setup.exe").arg(versionText);
#elif defined(Q_OS_MACOS)
    const auto arch = QSysInfo::currentCpuArchitecture() == QStringLiteral("arm64")
        ? QStringLiteral("arm64") : QStringLiteral("x64");
    installer = QStringLiteral("Musea-%1-macos-%2.dmg").arg(versionText, arch);
#else
    installer = QStringLiteral("Musea-%1-linux-x64.tar.gz").arg(versionText);
#endif
    for (const auto& asset : release.value(QStringLiteral("assets")).toArray()) {
        const auto file = asset.toObject();
        if (file.value(QStringLiteral("name")).toString() == installer
            && file.value(QStringLiteral("state")).toString() == QStringLiteral("uploaded")) {
            finish(QStringLiteral("发现新版本 %1。").arg(versionText), QUrl(QString::fromLatin1(releasePage) + tag),
                   release.value(QStringLiteral("body")).toString().trimmed().left(500));
            return;
        }
    }
    // 本平台资产暂缺时仍提示新版本，并给出发布页链接供手动下载。
    finish(QStringLiteral("发现新版本 %1，暂未提供本平台安装包，可前往下载页查看。").arg(versionText),
           QUrl(QString::fromLatin1(releasePage) + tag),
           release.value(QStringLiteral("body")).toString().trimmed().left(500));
}

void UpdateChecker::finish(const QString& status, const QUrl& releaseUrl, const QString& releaseNotes) {
    checking_ = false;
    status_ = status;
    releaseUrl_ = releaseUrl;
    releaseNotes_ = releaseNotes;
    emit statusChanged();
}
