#pragma once

#include <QNetworkAccessManager>
#include <QObject>
#include <QString>
#include <QUrl>
#include <QTemporaryDir>
#include <memory>

class UpdateChecker final : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool checking READ checking NOTIFY statusChanged)
    Q_PROPERTY(QString status READ status NOTIFY statusChanged)
    Q_PROPERTY(QString releaseNotes READ releaseNotes NOTIFY statusChanged)
    Q_PROPERTY(QUrl releaseUrl READ releaseUrl NOTIFY statusChanged)
    Q_PROPERTY(QString phase READ phase NOTIFY statusChanged)
    Q_PROPERTY(double progress READ progress NOTIFY progressChanged)

public:
    explicit UpdateChecker(const QString& currentVersion, const QUrl& endpoint = QUrl(
        QStringLiteral("https://api.github.com/repos/yanke1311/Musea/releases/latest")));

    bool checking() const { return checking_; }
    QString status() const { return status_; }
    QString releaseNotes() const { return releaseNotes_; }
    QUrl releaseUrl() const { return releaseUrl_; }

    Q_INVOKABLE void check();
    Q_INVOKABLE void download();
    Q_INVOKABLE void install();
    QString phase() const { return phase_; }
    double progress() const { return progress_; }

signals:
    void statusChanged();
    void progressChanged();

private:
    void handleReply(QNetworkReply* reply);
    void finish(const QString& status, const QUrl& releaseUrl = {}, const QString& releaseNotes = {});

    QString currentVersion_;
    QUrl endpoint_;
    bool checking_ = false;
    QString status_;
    QString releaseNotes_;
    QUrl releaseUrl_;
    QUrl assetUrl_;
    QString installerName_, phase_;
    QByteArray expectedDigest_;
    qint64 assetSize_ = 0;
    double progress_ = 0;
    std::unique_ptr<QTemporaryDir> staging_;
    QNetworkAccessManager network_;
};
