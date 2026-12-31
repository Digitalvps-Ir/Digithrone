#pragma once
#include <QString>
#include <deque>

namespace LogBatch {
// Keep the same nonempty tail as split + trim, without allocating discarded
// lines on the GUI thread. Insert before newer lines, after the previous batch.
inline void appendTail(std::deque<QString> &held, const QString &batch, size_t limit) {
    std::deque<QString> tail;
    qsizetype end = batch.size();
    while (end > 0 && tail.size() < limit) {
        const auto start = batch.lastIndexOf(QLatin1Char('\n'), end - 1) + 1;
        if (start != end) tail.push_front(batch.mid(start, end - start));
        end = start - 1;
    }
    while (held.size() > limit - tail.size()) held.pop_front();
    if (held.empty()) held.swap(tail);
    else for (auto &line : tail) held.push_back(std::move(line));
}
}
