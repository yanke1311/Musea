#include "../update_checker.h"

#include <QCoreApplication>
#ifdef Q_OS_MACOS
#include <QDesktopServices>
#include <QGuiApplication>

class DiskImageHandler : public QObject {
    Q_OBJECT
public:
    QUrl opened;
public slots:
    void capture(const QUrl& url) { opened = url; }
};
#include "update_checker_test.moc"
#endif
#include <QEventLoop>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSysInfo>
#include <QTcpServer>
#include <QTcpSocket>
#include <QTimer>
#include <QCryptographicHash>
#include <QFile>

namespace {
const QStringList installers{
    QStringLiteral("Musea-1.10.0-windows-x64-setup.exe"),
    QStringLiteral("Musea-1.10.0-linux-x64.tar.gz"),
    QStringLiteral("Musea-1.10.0-macos-arm64.dmg"),
    QStringLiteral("Musea-1.10.0-macos-x64.dmg")};

qsizetype nativeInstaller() {
#if defined(Q_OS_WIN)
    return 0;
#elif defined(Q_OS_MACOS)
    return QSysInfo::currentCpuArchitecture() == QStringLiteral("arm64") ? 2 : 3;
#else
    return 1;
#endif
}

QByteArray release(const QString& tag, const QJsonArray& assets = {}, bool draft = false) {
    return QJsonDocument(QJsonObject{{"draft", draft}, {"prerelease", false}, {"tag_name", tag},
        {"html_url", "https://example.invalid"}, {"body", "Testing release."}, {"assets", assets}})
        .toJson(QJsonDocument::Compact);
}

void verify(const QByteArray& httpStatus, const QByteArray& body,
            const QString& expectedStatus, const QUrl& expectedUrl = {}) {
    QTcpServer server;
    if (!server.listen(QHostAddress::LocalHost)) qFatal("could not start the HTTP fixture");

    const QByteArray response = "HTTP/1.1 " + httpStatus + "\r\nConnection: close\r\nContent-Type: application/json\r\n"
        + "Content-Length: " + QByteArray::number(body.size()) + "\r\n\r\n" + body;
    int requests = 0;
    QObject::connect(&server, &QTcpServer::newConnection, &server, [&] {
        auto* socket = server.nextPendingConnection();
        ++requests;
        QObject::connect(socket, &QTcpSocket::readyRead, socket, [socket, &response] {
            if (!socket->peek(socket->bytesAvailable()).contains("\r\n\r\n")) return;
            const auto request = socket->readAll();
            if (request.startsWith("GET /latest.json "))
                socket->write("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            else
                socket->write(response);
            socket->disconnectFromHost();
        });
    });

    UpdateChecker checker(QStringLiteral("1.9.0"), QUrl(QStringLiteral("http://127.0.0.1:%1").arg(server.serverPort())));
    QEventLoop loop;
    QObject::connect(&checker, &UpdateChecker::statusChanged, &loop, [&] {
        if (!checker.checking()) loop.quit();
    });
    QTimer::singleShot(5000, &loop, &QEventLoop::quit);
    checker.check();
    if (!checker.checking()) qFatal("the check did not enter the loading state");
    checker.check();
    loop.exec();
    const QString expectedNotes = expectedUrl.isEmpty() ? QString() : QStringLiteral("Testing release.");
    if (checker.checking() || requests != 2 || checker.status() != expectedStatus
        || checker.releaseUrl() != (httpStatus != "200 OK" || expectedStatus.startsWith("无法识别") ? QUrl("https://github.com/yanke1311/Musea/releases/latest") : expectedUrl) || checker.releaseNotes() != expectedNotes) {
        qFatal("unexpected update result: %s (%s)", qPrintable(checker.status()), qPrintable(checker.releaseUrl().toString()));
    }
}

#if defined(Q_OS_WIN) || defined(Q_OS_MACOS)
void verifyDownload(const QString& installerPath) {
    QFile installer(installerPath);
    if (!installerPath.isEmpty() && !installer.open(QIODevice::ReadOnly))
        qFatal("could not open the installer fixture");
    const QByteArray payload = installerPath.isEmpty() ? QByteArray(32768, 'a') : installer.readAll();
    QTcpServer server;
    if (!server.listen(QHostAddress::LocalHost)) qFatal("could not start the download fixture");
    const auto origin = QStringLiteral("http://127.0.0.1:%1").arg(server.serverPort());
    const auto asset = QStringLiteral("/yanke1311/Musea/releases/download/v1.10.0/") + installers.at(nativeInstaller());
    const auto document = release(QStringLiteral("v1.10.0"), {QJsonObject{
        {"name", installers.at(nativeInstaller())}, {"state", "uploaded"}, {"size", payload.size()},
        {"browser_download_url", origin + asset},
        {"digest", QStringLiteral("sha256:") + QString::fromLatin1(QCryptographicHash::hash(payload, QCryptographicHash::Sha256).toHex())}}});
    int downloads = 0;
    QObject::connect(&server, &QTcpServer::newConnection, &server, [&] {
        auto* socket = server.nextPendingConnection();
        QObject::connect(socket, &QTcpSocket::readyRead, socket, [&, socket] {
            if (!socket->peek(socket->bytesAvailable()).contains("\r\n\r\n")) return;
            const auto request = socket->readAll();
            const bool downloading = request.startsWith("GET " + asset.toUtf8() + ' ');
            const auto bytes = downloading ? (++downloads == 1 ? QByteArray(payload.size(), 'b') : payload) : document;
            socket->write("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: "
                          + QByteArray::number(bytes.size()) + "\r\n\r\n" + bytes);
            socket->disconnectFromHost();
        });
    });
    UpdateChecker checker(QStringLiteral("1.9.0"), QUrl(origin + QStringLiteral("/release")));
    bool sawProgress = false;
    QObject::connect(&checker, &UpdateChecker::progressChanged, &checker, [&] {
        sawProgress |= checker.progress() > 0;
    });
    auto wait = [&](const QString& phase, int timeout = 10000) {
        QEventLoop loop;
        QObject::connect(&checker, &UpdateChecker::statusChanged, &loop, [&] {
            if (checker.phase() == phase) loop.quit();
        });
        QTimer::singleShot(timeout, &loop, &QEventLoop::quit);
        if (checker.phase() != phase) loop.exec();
        if (checker.phase() != phase) qFatal("expected phase %s, got %s", qPrintable(phase), qPrintable(checker.phase()));
        qInfo("Reached %s", qPrintable(phase));
    };
    checker.check();
    wait(QStringLiteral("available"));
    checker.download();
    wait(QStringLiteral("failed"));
    checker.download();
    wait(QStringLiteral("ready"));
    if (!sawProgress || checker.progress() != 1) qFatal("download progress did not reach completion");
#ifdef Q_OS_MACOS
    DiskImageHandler handler;
    QDesktopServices::setUrlHandler("file", &handler, "capture");
    checker.install();
    QDesktopServices::unsetUrlHandler("file");
    QFile image(handler.opened.toLocalFile());
    if (handler.opened.fileName() != installers.at(nativeInstaller()) ||
        !image.open(QIODevice::ReadOnly) || image.readAll() != payload)
        qFatal("expected the verified native DMG");
#else
    if (!installerPath.isEmpty()) {
        checker.install();
        wait(QStringLiteral("installing"));
        wait(QString(), 90000);
        if (checker.status() != QStringLiteral("安装完成。")) qFatal("installer did not complete");
    }
#endif
}
#endif
}

int main(int argc, char** argv) {
#ifdef Q_OS_MACOS
    qputenv("QT_QPA_PLATFORM", "offscreen");
    QGuiApplication app(argc, argv);
#else
    QCoreApplication app(argc, argv);
#endif
    const QUrl releasePage(QStringLiteral("https://github.com/yanke1311/Musea/releases/tag/v1.10.0"));
    const auto available = QStringLiteral("发现新版本 1.10.0。");
    const auto missing = QStringLiteral("发现新版本 1.10.0，请前往下载页查看本平台安装包。");
    for (qsizetype index = 0; index < installers.size(); ++index) {
        const QJsonObject asset{{"name", installers.at(index)}, {"state", "uploaded"}};
        verify("200 OK", release("v1.10.0", {asset}), index == nativeInstaller() ? available : missing, releasePage);
    }
    const QJsonObject pending{{"name", installers.at(nativeInstaller())}, {"state", "new"}};
    verify("200 OK", release("v1.10.0", {pending}), missing, releasePage);
    verify("200 OK", release("v1.10.0"), missing, releasePage);
    verify("200 OK", release("v1.9.0"), QStringLiteral("当前已是最新版本。"));
    verify("200 OK", release("v1.8.0"), QStringLiteral("当前已是最新版本。"));
    verify("200 OK", release("v1.10.0-rc1"), QStringLiteral("无法识别 GitHub 返回的正式版本。"));
    verify("200 OK", release("v1.10.0", {}, true), QStringLiteral("无法识别 GitHub 返回的正式版本。"));
    verify("404 Not Found", "{}", QStringLiteral("暂时没有可查询的公开正式版本。"));
    verify("500 Internal Server Error", "{}", QStringLiteral("无法连接 GitHub 检查更新，请稍后重试。"));
#if defined(Q_OS_WIN) || defined(Q_OS_MACOS)
    verifyDownload(app.arguments().value(1));
#endif
    qInfo("Update checker verified against local HTTP responses.");
}
