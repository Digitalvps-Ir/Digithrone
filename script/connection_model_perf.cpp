// Run against the Qt model in isolation. No network, settings or running core required.
#include "include/ui/utils/ConnectionsTreeModel.h"
#include <QCoreApplication>
#include <QElapsedTimer>
#include <cstdio>
#include <cstdlib>
#include <algorithm>
#include "include/ui/utils/ProcessIcon.h"
#include "include/ui/utils/LogBatch.h"

// Isolate the model from desktop icons, profile settings and the native core.
// This workload uses IPv4 destinations and short tags only.
QIcon ProcessIcon::ForPath(const QString &) { return {}; }
QString ReadableSize(const qint64 &v) { return QString::number(v); }
QString ShortDisplayName(const QString &name, int n) { return name.left(n); }
QString Stats::EndpointHost(const QString &s) { return s.section(':', 0, 0); }
bool Stats::SortIsDescending(ConnectionSort sort, bool ascending) {
    return sort == ByProcess ? ascending : sort != Default && !ascending;
}

#define REQUIRE(x) do { if (!(x)) { std::fprintf(stderr, "failed line %d\n", __LINE__); std::abort(); } } while (false)

int main(int argc, char **argv) {
    QCoreApplication app(argc, argv);
    for (size_t limit : {0, 1, 2, 5, 500}) {
        std::deque<QString> expected, actual;
        for (const QString &batch : QStringList{"old", "\n\n", "a\n\nb\n", "", "abc", "\nx\ny", QString("abcd\n").repeated(20000)}) {
            for (const auto &line : batch.split('\n', Qt::SkipEmptyParts)) expected.push_back(line);
            while (expected.size() > limit) expected.pop_front();
            LogBatch::appendTail(actual, batch, limit);
            REQUIRE(actual == expected);
        }
    }
    using namespace Stats;
    ConnectionsTreeModel model;
    QList<ConnectionMetadata> rows;
    for (int i = 0; i < 5000; ++i) {
        ConnectionMetadata c{};
        c.id = QString::number(i);
        c.process = QString::number(i % 30);
        c.dest = "10.0.0.1:" + QString::number(1024 + i % 3000);
        c.network = "tcp";
        c.upload = i;
        rows.append(c);
    }
    int layouts = 0, updates = 0;
    QObject::connect(&model, &QAbstractItemModel::layoutChanged, [&]{ ++layouts; });
    QObject::connect(&model, &QAbstractItemModel::dataChanged, [&]{ ++updates; });
    model.setConnections(rows, Default, false);
    QPersistentModelIndex first(model.index(0, 0, model.index(0, 0)));
    REQUIRE(model.connectionIdsAt(first).size() == 2);
    for (int mode = 0; mode < 3; ++mode) {
        layouts = updates = 0;
        QList<qint64> times;
        for (int i = 0; i < 60; ++i) {
            if (mode == 0) rows.detach();
            if (mode == 1) {
                for (auto &row : rows) { row.download += 3; row.uploadSpeed += 2; }
            } else if (mode == 2) rows.last().rule = QString::number(i);
            QElapsedTimer timer;
            timer.start();
            model.setConnections(rows, Default, false);
            times.append(timer.nsecsElapsed());
            REQUIRE(first.isValid() && model.metaAt(first)->download == rows.at(0).download);
            REQUIRE(model.groupAt(0)->children.front()->download == 2 * rows.at(0).download);
            REQUIRE(model.groupAt(0)->totalUploadSpeed == 167 * rows.at(0).uploadSpeed);
        }
        std::sort(times.begin(), times.end());
        std::printf("mode=%d p50_us=%lld p95_us=%lld layouts=%d updates=%d\n", mode,
                    times.at(30)/1000, times.at(56)/1000, layouts, updates);
#ifndef BASELINE
        REQUIRE(layouts == (mode == 2 ? 60 : 0));
        REQUIRE((updates > 0) == (mode == 1));
#endif
    }
    model.setConnections(rows, ByDownload, false);
    rows[1].download = 100000;
    model.setConnections(rows, ByDownload, false);
    REQUIRE(model.groupAt(0)->processName == "1");
    model.setConnections(rows, ByDownload, true);
    REQUIRE(model.groupAt(0)->processName != "1");
    model.setConnections(rows, Default, false);
    model.setConnections(rows, ByProcess, false);
    REQUIRE(!model.groupAt(0)->children.front()->destKey.isEmpty());
    model.setConnections(rows, Default, false);
    rows[3000].download = 5;
    model.setConnections(rows, Default, false);
    REQUIRE(model.groupAt(0)->children.front()->download == 185 && model.metaAt(first)->download == 180);
    rows[0].id = "replacement";
    model.setConnections(rows, Default, false);
    REQUIRE(model.connectionIdsAt(first).front() == "replacement");
    model.setConnections({}, Default, false);
    REQUIRE(!first.isValid() && model.rowCount() == 0);
}
