// Runs ZERO's two windows: the floating pill and the settings app. The pill is
// told what to show on stdin; the settings app acts only by running `zero`.
//   zero-ui FILE.qml [ZERO_PROGRAM]
#include <QGuiApplication>
#include <QProcess>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QSocketNotifier>
#include <QUrl>
#include <unistd.h>

class Bridge : public QObject {
  Q_OBJECT
public:
  explicit Bridge(QString program) : program_(std::move(program)) {}
  Q_INVOKABLE QString run(const QStringList &arguments) {
    if (program_.isEmpty()) return {};
    QProcess process;
    process.start(program_, arguments);
    process.waitForFinished(3000);
    return QString::fromUtf8(process.readAllStandardOutput());
  }

private:
  QString program_;
};

int main(int argc, char **argv) {
  QGuiApplication app(argc, argv);
  app.setApplicationName("ZERO");
  app.setDesktopFileName("zero");
  if (argc < 2) return 2;
  Bridge bridge(argc > 2 ? QString::fromLocal8Bit(argv[2]) : QString());
  QQmlApplicationEngine engine;
  engine.rootContext()->setContextProperty("bridge", &bridge);
  engine.load(QUrl::fromLocalFile(QString::fromLocal8Bit(argv[1])));
  if (engine.rootObjects().isEmpty()) return 1;
  QObject *window = engine.rootObjects().first();

  QByteArray pending;
  QSocketNotifier input(STDIN_FILENO, QSocketNotifier::Read);
  input.setEnabled(argc == 2);
  QObject::connect(&input, &QSocketNotifier::activated, [&] {
    char bytes[4096];
    const ssize_t got = read(STDIN_FILENO, bytes, sizeof bytes);
    if (got <= 0) return app.quit(); // ZERO is gone
    pending.append(bytes, got);
    for (qsizetype end; (end = pending.indexOf('\n')) >= 0;) {
      const QStringList part = QString::fromUtf8(pending.left(end)).split('\t');
      pending.remove(0, end + 1);
      if (part.size() == 3) {
        QMetaObject::invokeMethod(window, "present", Q_ARG(QVariant, part[0]),
                                  Q_ARG(QVariant, part[1].toInt()), Q_ARG(QVariant, part[2]));
      }
    }
  });
  return app.exec();
}

#include "ui.moc"
