#include "video_preview.h"

#include <QVideoFrame>
#include <cmath>

VideoPreview::VideoPreview(QObject* parent) : QObject(parent) {
    tick_.setInterval(300);
    timeout_.setSingleShot(true);
    timeout_.setInterval(15000);
    // 解码与画框的可见性解耦，隐藏的 QML 画框也能等到首帧再淡入。
    // 平台 MV 是带音轨的独立视频，音画均由主播放器驱动。
    connect(&directSink_, &QVideoSink::videoFrameChanged, this, [this](const QVideoFrame& frame) {
        if (!direct_ || !master_ || !frame.isValid()) return;
        if (sink_) sink_->setVideoFrame(frame);
        setReady(true);
    });
    player_.setVideoSink(&decoderSink_);
    connect(&decoderSink_, &QVideoSink::videoFrameChanged, this, [this](const QVideoFrame& frame) {
        if (!frame.isValid() || !aligned_ || player_.source().isEmpty() || !master_) return;
        if (!ready_) {
            const qint64 target = qMin(master_->position(), qMax<qint64>(0, player_.duration() - 1));
            const qint64 frameMs = frame.startTime() < 0 ? player_.position() : frame.startTime() / 1000;
            if (std::abs(frameMs - target) > 1200) return;
            timeout_.stop();
            setReady(true);
        }
        if (sink_) sink_->setVideoFrame(frame);
    });
    connect(&tick_, &QTimer::timeout, this, [this] { synchronize(); });
    connect(&timeout_, &QTimer::timeout, this, &VideoPreview::failed);
    // B 站的兼容 MP4 可能自带音轨，底栏播放器仍独占音频输出。
    connect(&player_, &QMediaPlayer::tracksChanged, this, [this] {
        if (player_.activeAudioTrack() != -1) player_.setActiveAudioTrack(-1);
    });
    connect(&player_, &QMediaPlayer::mediaStatusChanged, this, [this] { synchronize(); });
    connect(&player_, &QMediaPlayer::seekableChanged, this, [this] { synchronize(); });
    connect(&player_, &QMediaPlayer::errorOccurred, this, [this](auto error) {
        if (error != QMediaPlayer::NoError && !player_.source().isEmpty()) emit failed();
    });
}

void VideoPreview::setMaster(QMediaPlayer* master, bool direct) {
    if (master_) {
        disconnect(master_, nullptr, this, nullptr);
        if (direct_) master_->setVideoSink(nullptr);
    }
    if (direct_ || direct) {
        setSource({});
        directSink_.setVideoFrame({});
        if (sink_) sink_->setVideoFrame({});
    }
    direct_ = direct;
    master_ = master;
    if (direct_) {
        master_->setVideoSink(&directSink_);
        return;
    }
    lastMasterPosition_ = -1;
    connect(master, &QMediaPlayer::positionChanged, this, [this](qint64 position) {
        const bool jumped = lastMasterPosition_ < 0 || std::abs(position - lastMasterPosition_) > 900;
        lastMasterPosition_ = position;
        if (jumped) synchronize(true);
    });
    connect(master, &QMediaPlayer::playbackStateChanged, this, [this] { synchronize(true); });
    connect(master, &QMediaPlayer::mediaStatusChanged, this, [this] { synchronize(); });
    synchronize(true);
}

void VideoPreview::setSource(const QUrl& source) {
    tick_.stop();
    timeout_.stop();
    aligned_ = false;
    lastSeek_.invalidate();
    setReady(false);
    if (!source.isEmpty() && sink_) sink_->setVideoFrame({});
    player_.setSource(source);
    if (!player_.source().isEmpty()) {
        tick_.start();
        timeout_.start();
    }
}

void VideoPreview::attachSink(QObject* object) {
    sink_ = qobject_cast<QVideoSink*>(object);
    if (sink_ && ready_) sink_->setVideoFrame(direct_ ? directSink_.videoFrame() : decoderSink_.videoFrame());
}

void VideoPreview::setReady(bool value) {
    if (ready_ == value) return;
    ready_ = value;
    emit readyChanged();
}

void VideoPreview::synchronize(bool jump) {
    if (!master_ || player_.source().isEmpty()) return;
    const auto status = player_.mediaStatus();
    if (status == QMediaPlayer::NoMedia || status == QMediaPlayer::LoadingMedia
        || status == QMediaPlayer::InvalidMedia) return;

    const auto masterStatus = master_->mediaStatus();
    const bool play = master_->playbackState() == QMediaPlayer::PlayingState
        && masterStatus != QMediaPlayer::LoadingMedia && masterStatus != QMediaPlayer::StalledMedia;
    const qint64 target = qMin(master_->position(), qMax<qint64>(0, player_.duration() - 1));
    if (!aligned_ && !player_.isSeekable() && target > 350) return;
    const bool firstAlignment = !aligned_;
    aligned_ = true;
    const auto drift = target - player_.position();
    const bool canCorrect = status != QMediaPlayer::StalledMedia && lastSeek_.isValid() && lastSeek_.elapsed() > 1400;
    if (player_.isSeekable() && std::abs(drift) > 250 && (firstAlignment || jump || (canCorrect && std::abs(drift) > 850))) {
        lastSeek_.start();
        player_.setPosition(target);
    }
    if (firstAlignment && !lastSeek_.isValid()) lastSeek_.start();
    if (status == QMediaPlayer::EndOfMedia && !jump) return;
    if (play && player_.playbackState() != QMediaPlayer::PlayingState) player_.play();
    else if (!play && player_.playbackState() != QMediaPlayer::PausedState) player_.pause();
}
