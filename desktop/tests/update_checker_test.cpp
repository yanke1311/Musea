#include "../update_checker.h"

#include <QCoreApplication>
#include <QEventLoop>
#include <QTcpServer>
#include <QTcpSocket>
#include <QTimer>

namespace {
QByteArray release(const QByteArray& tag, bool withInstaller = true) {
    const QByteArray asset = withInstaller
        ? R"({"name":"Musea-1.10.0-windows-x64-setup.exe","state":"uploaded"})" : "";
    return R"({"draft":false,"prerelease":false,"tag_name":")" + tag
        + R"(","html_url":"https://example.invalid","body":"Testing release.","assets":[)" + asset + "]}";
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
            socket->readAll();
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
    if (checker.checking() || requests != 1 || checker.status() != expectedStatus
        || checker.releaseUrl() != expectedUrl || checker.releaseNotes() != expectedNotes) {
        qFatal("unexpected update result: %s (%s)", qPrintable(checker.status()), qPrintable(checker.releaseUrl().toString()));
    }
}
}

int main(int argc, char** argv) {
    QCoreApplication app(argc, argv);
    verify("200 OK", release("v1.10.0"), QStringLiteral("发现新版本 1.10.0。"),
           QUrl(QStringLiteral("https://github.com/yanke1311/Musea/releases/tag/v1.10.0")));
    verify("200 OK", release("v1.10.0", false), QStringLiteral("最新正式版本暂未提供 Windows x64 安装包。"));
    verify("200 OK", release("v1.9.0"), QStringLiteral("当前已是最新版本。"));
    verify("200 OK", release("v1.8.0"), QStringLiteral("当前已是最新版本。"));
    verify("200 OK", release("v1.10.0-rc1"), QStringLiteral("无法识别 GitHub 返回的正式版本。"));
    verify("200 OK", release("v1.10.0").replace("\"draft\":false", "\"draft\":true"), QStringLiteral("无法识别 GitHub 返回的正式版本。"));
    verify("404 Not Found", "{}", QStringLiteral("暂时没有可查询的公开正式版本。"));
    verify("500 Internal Server Error", "{}", QStringLiteral("无法连接 GitHub 检查更新，请稍后重试。"));
    qInfo("Update checker verified against local HTTP responses.");
}
