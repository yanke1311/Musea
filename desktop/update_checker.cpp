#include "update_checker.h"
#include <QtConcurrent>
#include <QDir>
#include <QDesktopServices>
#include <QFile>
#include <QFileInfo>
#include <QProcess>
#include <QSysInfo>
#include <QTimer>
#include <QtEndian>

namespace {
const QString latest = QStringLiteral("https://github.com/yanke1311/Musea/releases/latest");

std::string platform() {
#if defined(Q_OS_WIN)
    return "windows-x64-setup.exe";
#elif defined(Q_OS_MACOS)
    return QSysInfo::currentCpuArchitecture() == "arm64" ? "macos-arm64.dmg" : "macos-x64.dmg";
#else
    return "linux-x64.tar.gz";
#endif
}

QString text(const rust::String& value) {
    return QString::fromUtf8(value.data(), value.size());
}
}

UpdateChecker::UpdateChecker(const QString& version, const QUrl& endpoint, const QString& cache)
    : currentVersion_(version), endpoint_(endpoint), cache_(cache) {}

void UpdateChecker::check() {
    if (checking_ || phase_ == "downloading" || phase_ == "installing") return;
    phase_.clear();
    staging_.reset();
    checking_ = true;
    status_ = QStringLiteral("正在检查更新…");
    releaseNotes_.clear();
    releaseUrl_.clear();
    emit statusChanged();

    using Result = std::pair<musea::UpdateInfo, QString>;
    auto* watcher = new QFutureWatcher<Result>(this);
    connect(watcher, &QFutureWatcher<Result>::finished, this, [this, watcher] {
        watcher->deleteLater();
        auto [info, error] = watcher->result();
        if (!error.isEmpty()) {
            finish(error, QUrl(latest));
            return;
        }
        if (info.version.empty()) {
            finish(QStringLiteral("当前已是最新版本。"));
            return;
        }
        info_ = std::move(info);
        const auto version = text(info_.version);
        const auto page = QUrl(QStringLiteral("https://github.com/yanke1311/Musea/releases/tag/v") + version);
        auto message = QStringLiteral("发现新版本 %1。").arg(version);
        if (info_.name.empty())
            message = QStringLiteral("发现新版本 %1，请前往下载页查看本平台安装包。").arg(version);
#if defined(Q_OS_WIN) || defined(Q_OS_MACOS)
        if (info_.size > 0) phase_ = QStringLiteral("available");
#endif
        finish(message, page, text(info_.notes));
    });
    watcher->setFuture(QtConcurrent::run([version = currentVersion_.toStdString(), url = endpoint_.toString().toStdString()]() -> Result {
        try {
            return {musea::check_update(version, platform(), url), QString()};
        } catch (const std::exception& e) {
            return {musea::UpdateInfo{}, QString::fromUtf8(e.what())};
        }
    }));
}

void UpdateChecker::download() {
    if (checking_ || (phase_ != "available" && phase_ != "failed")) return;
    if (!staging_) staging_ = std::make_unique<QTemporaryDir>(QDir::temp().filePath("Musea-update-XXXXXX"));
    const auto dir = cache_.isEmpty() ? staging_->path() : cache_;
    if (!staging_->isValid() || !QDir().mkpath(dir)) {
        staging_.reset();
        phase_ = QStringLiteral("failed");
        status_ = QStringLiteral("无法创建更新目录，请检查磁盘空间和目录权限。");
        emit statusChanged();
        return;
    }
    installerName_ = text(info_.name);
    const auto part = QDir(dir).filePath(installerName_ + ".part");
    const auto target = staging_->filePath(installerName_);
    phase_ = QStringLiteral("downloading");
    status_ = QStringLiteral("正在下载并校验更新…");
    progress_ = 0;
    emit progressChanged();
    emit statusChanged();

    auto* watcher = new QFutureWatcher<QString>(this);
    auto* timer = new QTimer(watcher);
    connect(timer, &QTimer::timeout, this, [this, part] {
        progress_ = qMin(0.99, double(QFileInfo(part).size()) / info_.size);
        emit progressChanged();
    });
    timer->start(200);
    connect(watcher, &QFutureWatcher<QString>::finished, this, [this, watcher, timer] {
        timer->stop();
        watcher->deleteLater();
        const auto error = watcher->result();
        if (error.isEmpty()) {
            phase_ = QStringLiteral("ready");
            status_ = QStringLiteral("下载完成，可以安装。");
            progress_ = 1;
            emit progressChanged();
        } else {
            phase_ = QStringLiteral("failed");
            status_ = error;
        }
        emit statusChanged();
    });
    watcher->setFuture(QtConcurrent::run([info = info_, part, target, url = endpoint_.toString().toStdString()] {
        try {
            musea::download_update(info, part.toStdString(), url);
            if (!QFile::rename(part, target)) return QStringLiteral("无法保存安装包，请检查临时目录权限。");
            return QString();
        } catch (const std::exception& e) {
            return QString::fromUtf8(e.what());
        }
    }));
}

void UpdateChecker::install() {
    if (phase_ != QStringLiteral("ready") || !staging_) return;
#if defined(Q_OS_MACOS)
    const auto path = staging_->filePath(installerName_);
    if (!QFileInfo::exists(path)) {
        phase_ = QStringLiteral("failed");
        status_ = QStringLiteral("安装包已移除，请重新下载。");
    } else if (QDesktopServices::openUrl(QUrl::fromLocalFile(path))) {
        status_ = QStringLiteral("请在打开的磁盘映像中将 Musea 拖入“应用程序”文件夹。");
    } else {
        status_ = QStringLiteral("无法打开磁盘映像，请重试或打开下载页。");
    }
    emit statusChanged();
#elif defined(Q_OS_WIN)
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
