#pragma once

#include <QJsonObject>
#include <QNetworkAccessManager>
#include <QTimer>
#include <QVariantMap>
#include <functional>

class StartupCache;

class ListeningLetters final : public QObject {
    Q_OBJECT
    Q_PROPERTY(QVariantMap current READ current NOTIFY changed)
    Q_PROPERTY(bool canAdvance READ canAdvance NOTIFY changed)

public:
    explicit ListeningLetters(StartupCache& cache);
    void setEnabled(bool enabled);
    QVariantMap current() const { return current_; }
    bool canAdvance() const { return rows_.size() > 1; }
    Q_INVOKABLE void advance();

signals:
    void changed();

private:
    void refresh();
    void fetchNext();
    void request(const QString& path, std::function<void(QJsonObject)> complete);
    void save() const;

    StartupCache& cache_;
    QNetworkAccessManager network_;
    QTimer timer_;
    QVariantList rows_;
    QVariantMap current_;
    QList<qsizetype> pending_;
    bool enabled_ = false;
    quint64 generation_ = 0;
    bool failed_ = false;
};
