#pragma once

#include <QNetworkAccessManager>
#include <QObject>
#include <QString>
#include <QUrl>

class UpdateChecker final : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool checking READ checking NOTIFY statusChanged)
    Q_PROPERTY(QString status READ status NOTIFY statusChanged)
    Q_PROPERTY(QString releaseNotes READ releaseNotes NOTIFY statusChanged)
    Q_PROPERTY(QUrl releaseUrl READ releaseUrl NOTIFY statusChanged)

public:
    explicit UpdateChecker(const QString& currentVersion, const QUrl& endpoint = QUrl(
        QStringLiteral("https://api.github.com/repos/yanke1311/Musea/releases/latest")));

    bool checking() const { return checking_; }
    QString status() const { return status_; }
    QString releaseNotes() const { return releaseNotes_; }
    QUrl releaseUrl() const { return releaseUrl_; }

    Q_INVOKABLE void check();

signals:
    void statusChanged();

private:
    void handleReply(QNetworkReply* reply);
    void finish(const QString& status, const QUrl& releaseUrl = {}, const QString& releaseNotes = {});

    QNetworkAccessManager network_;
    QString currentVersion_;
    QUrl endpoint_;
    bool checking_ = false;
    QString status_;
    QString releaseNotes_;
    QUrl releaseUrl_;
};
