#pragma once

#include <QCoreApplication>
#include <QEvent>
#include <QList>
#include <QObject>
#include <QPointer>

#include <functional>
#include <utility>

// Live language switching installs or removes a QTranslator, which makes Qt post one
// QEvent::LanguageChange to the application object. uic-generated retranslateUi() is never
// called automatically, and code-built dialogs need to refresh labels they created by hand.
// onRetranslate() records a callback owned by the target object; the small application event
// filter invokes every live callback when the translator changes, so already-open dialogs and
// their nested widgets retranslate in place. Qt deletes the widgets normally and QPointer
// drops the dead entries, so no object is kept alive by the registry.
namespace Language {
    class Hub final : public QObject {
    public:
        struct Entry {
            QPointer<QObject> context;
            std::function<void()> apply;
        };

        QList<Entry> entries;

        bool eventFilter(QObject *watched, QEvent *event) override {
            if (watched == QCoreApplication::instance() && event->type() == QEvent::LanguageChange) {
                // Copy so a callback that creates or closes a dialog cannot invalidate iteration.
                const auto pending = entries;
                for (const auto &entry : pending) {
                    if (entry.context && entry.apply) entry.apply();
                }
                auto &list = entries;
                list.removeIf([](const Entry &entry) { return entry.context.isNull(); });
            }
            return QObject::eventFilter(watched, event);
        }
    };

    inline Hub &hub() {
        static Hub *instance = [] {
            auto *created = new Hub;
            QCoreApplication::instance()->installEventFilter(created);
            return created;
        }();
        return *instance;
    }

    inline void onRetranslate(QObject *context, std::function<void()> apply) {
        if (context == nullptr || !apply) return;
        hub().entries.append({QPointer<QObject>(context), std::move(apply)});
    }
}
