#include "update_checker.h"

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QSysInfo>
#include <QTimer>
#include <QVersionNumber>
#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QProcess>
#include <QSaveFile>
#include <QtEndian>

namespace {
constexpr auto releasePage = "https://github.com/yanke1311/Musea/releases/tag/";

bool allowedDownload(const QUrl& url) {
    const auto host = url.host();
    return url.scheme() == QStringLiteral("https") && url.port(443) == 443 && url.userInfo().isEmpty()
        && (host == QStringLiteral("github.com") || host == QStringLiteral("release-assets.githubusercontent.com")
            || host == QStringLiteral("objects.githubusercontent.com"));
}
}

UpdateChecker::UpdateChecker(const QString& currentVersion, const QUrl& endpoint)
    : currentVersion_(currentVersion), endpoint_(endpoint) {}

void UpdateChecker::check() {
    if (checking_ || phase_ == QStringLiteral("downloading") || phase_ == QStringLiteral("installing")) return;
    phase_.clear();
    assetUrl_.clear();
    staging_.reset();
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
#if defined(Q_OS_WIN)
            const auto url = QUrl(file.value(QStringLiteral("browser_download_url")).toString());
            const auto path = QStringLiteral("/yanke1311/Musea/releases/download/%1/%2").arg(tag, installer);
            const bool fixture = endpoint_.scheme() == QStringLiteral("http")
                && endpoint_.host() == QStringLiteral("127.0.0.1")
                && url.scheme() == endpoint_.scheme() && url.host() == endpoint_.host() && url.port() == endpoint_.port();
            assetSize_ = file.value(QStringLiteral("size")).toInteger();
            if (assetSize_ > 0 && assetSize_ <= 1024LL * 1024 * 1024 && url.path() == path
                && (fixture || (allowedDownload(url) && url.host() == QStringLiteral("github.com")))) {
                assetUrl_ = url;
                installerName_ = installer;
                const auto digest = file.value(QStringLiteral("digest")).toString().toLatin1();
                expectedDigest_ = digest.startsWith("sha256:") ? digest.mid(7).toLower() : QByteArray();
                phase_ = QStringLiteral("available");
            }
#endif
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

void UpdateChecker::download() {
    if (checking_ || assetUrl_.isEmpty()
        || (phase_ != QStringLiteral("available") && phase_ != QStringLiteral("failed"))) return;
    staging_ = std::make_unique<QTemporaryDir>(QDir::temp().filePath(QStringLiteral("Musea-update-XXXXXX")));
    auto file = std::make_shared<QSaveFile>(staging_->filePath(installerName_));
    auto fail = [this] {
        staging_.reset();
        phase_ = QStringLiteral("failed");
        status_ = QStringLiteral("下载失败，请点击重试。");
        emit statusChanged();
    };
    if (!staging_->isValid() || !file->open(QIODevice::WriteOnly)) {
        fail();
        return;
    }
    phase_ = QStringLiteral("downloading");
    status_ = QStringLiteral("正在下载更新…");
    progress_ = 0;
    emit progressChanged();
    emit statusChanged();
    QNetworkRequest request(assetUrl_);
    request.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::UserVerifiedRedirectPolicy);
    request.setTransferTimeout(30000);
    auto* reply = network_.get(request);
    reply->setReadBufferSize(256 * 1024);
    auto hash = std::make_shared<QCryptographicHash>(QCryptographicHash::Sha256);
    auto consume = [this, reply, file, hash] {
        const auto bytes = reply->readAll();
        if (file->size() + bytes.size() > assetSize_ || file->write(bytes) != bytes.size()) return false;
        hash->addData(bytes);
        progress_ = double(file->size()) / double(assetSize_);
        emit progressChanged();
        return true;
    };
    connect(reply, &QNetworkReply::redirected, this, [reply](const QUrl& url) {
        if (allowedDownload(url)) emit reply->redirectAllowed();
        else reply->abort();
    });
    connect(reply, &QIODevice::readyRead, this, [reply, consume] {
        if (!consume()) reply->abort();
    });
    connect(reply, &QNetworkReply::finished, this, [this, reply, file, hash, consume, fail] {
        reply->deleteLater();
        if (reply->error() != QNetworkReply::NoError
            || reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt() != 200
            || !consume() || file->size() != assetSize_
            || (!expectedDigest_.isEmpty() && hash->result().toHex() != expectedDigest_)
            || !file->commit()) {
            if (file->isOpen()) {
                file->cancelWriting();
                file->commit();
            }
            fail();
            return;
        }
        phase_ = QStringLiteral("ready");
        status_ = QStringLiteral("下载完成，可以安装。");
        emit statusChanged();
    });
}

void UpdateChecker::install() {
#if defined(Q_OS_WIN)
    if (phase_ != QStringLiteral("ready") || !staging_) return;
    auto path = QDir::toNativeSeparators(staging_->filePath(installerName_));
    path.replace(QLatin1Char('\''), QStringLiteral("''"));
    // Inno Setup handles closing the running app when it needs to replace its files.
    const auto script = QStringLiteral(
        "$p='%1'; $dir=[IO.Path]::GetDirectoryName($p); "
        "try { $setup=Start-Process -FilePath $p -Wait -PassThru -ErrorAction Stop; "
        "if ($setup.ExitCode -eq 0) { Remove-Item -LiteralPath $p -ErrorAction Stop; "
        "Remove-Item -LiteralPath $dir -ErrorAction Stop; exit 0 } } catch {} "
        "[IO.File]::WriteAllText((Join-Path $dir 'install-incomplete'), '')").arg(path);
    QByteArray encoded;
    for (const auto ch : script) {
        const auto value = qToLittleEndian(ch.unicode());
        encoded.append(reinterpret_cast<const char*>(&value), sizeof(value));
    }
    const auto shell = QDir(qEnvironmentVariable("SystemRoot")).filePath(
        QStringLiteral("System32/WindowsPowerShell/v1.0/powershell.exe"));
    auto* helper = new QProcess(this);
    helper->setProgram(shell);
    helper->setArguments({QStringLiteral("-NoProfile"), QStringLiteral("-WindowStyle"), QStringLiteral("Hidden"),
                          QStringLiteral("-EncodedCommand"), QString::fromLatin1(encoded.toBase64())});
    if (helper->startDetached()) {
        staging_->setAutoRemove(false);
        phase_ = QStringLiteral("installing");
        status_ = QStringLiteral("已打开安装程序。");
        auto* monitor = new QTimer(this);
        connect(monitor, &QTimer::timeout, this, [this, monitor] {
            if (!QFileInfo::exists(staging_->path())) {
                phase_.clear();
                status_ = QStringLiteral("安装完成。");
            } else if (QFile::remove(staging_->filePath(QStringLiteral("install-incomplete")))) {
                staging_->setAutoRemove(true);
                phase_ = QStringLiteral("ready");
                status_ = QStringLiteral("安装未完成，可以重试。");
            } else {
                return;
            }
            monitor->stop();
            monitor->deleteLater();
            emit statusChanged();
        });
        monitor->start(1000);
    } else {
        status_ = QStringLiteral("无法打开安装程序，请重试。");
    }
    helper->deleteLater();
    emit statusChanged();
#endif
}

void UpdateChecker::finish(const QString& status, const QUrl& releaseUrl, const QString& releaseNotes) {
    checking_ = false;
    status_ = status;
    releaseUrl_ = releaseUrl;
    releaseNotes_ = releaseNotes;
    emit statusChanged();
}
