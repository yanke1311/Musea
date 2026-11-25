#pragma once

#include <QDir>
#include <QHash>
#include <QNetworkAccessManager>
#include <QObject>
#include <QVariantList>
#include <functional>

class StartupCache final : public QObject {
public:
    struct Section {
        QVariantList rows;
        QString seed;
        QString title;
        bool live = false;
    };

    explicit StartupCache(const QString& path);
    QString localCover(const QString& source) const;
    void fetchCover(const QString& source, std::function<void(QString)> complete);
    Section loadSection(const QString& name) const;
    bool saveSection(const QString& name, const Section& section) const;
    void prepareSection(const QVariantList& rows, std::function<void(QVariantList)> complete);
    void trim(const QString& currentCover) const;

private:
    QVariantList withLocalCovers(const QVariantList& rows) const;
    void prepareSection(const QVariantList& rows, std::function<void(QVariantList)> complete, bool retryMissing);
    QString coverPath(const QString& source) const;
    void finishCover(const QString& path, bool saved);

    QDir dir_;
    QNetworkAccessManager network_;
    QHash<QString, QList<std::function<void(QString)>>> pending_;
};
