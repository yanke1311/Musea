#pragma once

#include <QElapsedTimer>
#include <QMediaPlayer>
#include <QPointer>
#include <QTimer>
#include <QVideoSink>

class VideoPreview final : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool ready READ ready NOTIFY readyChanged)

public:
    explicit VideoPreview(QObject* parent = nullptr);
    bool ready() const { return ready_; }
    void setMaster(QMediaPlayer* master);
    void setSource(const QUrl& source);
    Q_INVOKABLE void attachSink(QObject* sink);

signals:
    void readyChanged();
    void failed();

private:
    void synchronize(bool jump = false);
    void setReady(bool value);
    QMediaPlayer player_;
    QVideoSink decoderSink_;
    QPointer<QMediaPlayer> master_;
    QPointer<QVideoSink> sink_;
    QTimer tick_;
    QTimer timeout_;
    QElapsedTimer lastSeek_;
    qint64 lastMasterPosition_ = -1;
    bool aligned_ = false;
    bool ready_ = false;
};
