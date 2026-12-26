#include "include/engine/services/SettingsService.h"

#include "include/database/SettingsSchema.h"
#include "include/database/entities/Profile.h"
#include "include/engine/EngineEvents.h"
#include "include/engine/EngineHost.h"
#include "include/engine/ThreadCheck.h"
#include "include/engine/services/SettingsRegistry.h"
#include "include/global/Configs.hpp"
#include "include/global/Logger.hpp"

#include <QHostAddress>
#include <QTcpServer>
#include <QTimer>

#include <memory>

namespace Engine::SettingsService {
    namespace Schema = Configs::SettingsSchema;

    namespace {
        ReloadRecovery reloadRecovery;
        quint64 reloadGeneration = 0;

        void SetReloadRecovery(const QString &state, int previousPort, int requestedPort, const QString &reason = {}) {
            reloadRecovery = {state, reason, previousPort, requestedPort};
            EngineEvents::ReloadRecoveryChanged();
        }

        QString StartFailureReason(StartOutcome outcome) {
            switch (outcome) {
                case StartOutcome::BuildFailed: return QStringLiteral("build_failed");
                case StartOutcome::TunFailed: return QStringLiteral("tun_failed");
                case StartOutcome::StrictRouteUnavailable: return QStringLiteral("strict_route_unavailable");
                case StartOutcome::CoreUnavailable: return QStringLiteral("core_unavailable");
                case StartOutcome::KillSwitchInactive: return QStringLiteral("kill_switch_inactive");
                case StartOutcome::NotFound: return QStringLiteral("profile_not_found");
                case StartOutcome::GroupUnavailable: return QStringLiteral("group_unavailable");
                case StartOutcome::Superseded: return QStringLiteral("superseded");
                case StartOutcome::Exiting: return QStringLiteral("exiting");
                case StartOutcome::Busy: return QStringLiteral("busy");
                case StartOutcome::Started: return {};
                default: return QStringLiteral("start_failed");
            }
        }
    }

    ReloadRecovery LastReloadRecovery() {
        ENGINE_CHECK_MAIN_THREAD();
        return reloadRecovery;
    }

    std::optional<ServiceError> Apply(const Configs::SettingsValues &proposed, const QStringList &keys, const ApplyOptions &options,
                                      ApplyResult *result) {
        ENGINE_CHECK_MAIN_THREAD();
        if (result != nullptr) *result = {};
        auto &settings = *Configs::dataManager->settingsRepo;
        if (settings.prepare_exit || settings.noSave) {
            return ServiceError{503, QStringLiteral("exiting"), QStringLiteral("DigiThrone is shutting down")};
        }
        const Configs::SettingsValues before = settings;
        const Configs::SettingsValues &current = settings;
        auto next = current;
        Schema::Copy(proposed, next, keys);
        if (next.random_inbound_port && !current.random_inbound_port) next.inbound_socks_port = MkPort(next.inbound_address);
        if (auto conflict = SettingsRegistry::PortConflict(current, next, false)) return conflict;

        const auto changed = Schema::Diff(current, next);
        if (changed.isEmpty()) return std::nullopt;
        // Check an externally occupied port before saving it or stopping a live connection.
        // The core still owns the old port, so probe only when the mixed inbound moves.
        if (changed.contains(QStringLiteral("inbound_socks_port")) && !next.disable_mixed_inbound && !next.random_inbound_port) {
            QHostAddress address;
            const auto listenAddress = next.inbound_address.trimmed();
            if (listenAddress.compare(QStringLiteral("localhost"), Qt::CaseInsensitive) == 0) {
                address = QHostAddress(QHostAddress::LocalHost);
            } else {
                address.setAddress(listenAddress);
            }
            if (!address.isNull()) {
                QTcpServer probe;
                if (!probe.listen(address, static_cast<quint16>(next.inbound_socks_port))) {
                    return ServiceError{409, QStringLiteral("port_in_use"),
                                        QStringLiteral("The mixed inbound port %1 is already in use at %2; choose a free port")
                                            .arg(next.inbound_socks_port).arg(listenAddress)};
                }
            }
        }
        Schema::Copy(next, settings, changed);
        settings.Save();

        const quint32 effects = Schema::EffectsOf(changed);
        auto *engine = host();
        if (result != nullptr) {
            const bool running = engine != nullptr && engine->runningSnapshot() != nullptr;
            result->changed = changed;
            result->effects = effects;
            result->restartNeeded = running && ((effects & (Schema::RestartProfile | Schema::RestartRouting)) != 0 ||
                                                ((effects & Schema::RestartTun) != 0 && settings.spmode_vpn));
        }
        if (engine != nullptr) engine->applySettingsEffects(changed, effects, options.interactive);
        EngineEvents::SettingsChanged(changed);
        // A mixed-inbound port change needs a new core listener. Reload only the running connection;
        // keep the GUI and its settings process alive. Defer until this settings transaction finishes.
        if (engine != nullptr && changed.contains(QStringLiteral("inbound_socks_port")) &&
            (effects & Schema::RestartProgram) == 0) {
            const auto running = engine->runningSnapshot();
            if (running != nullptr) {
                const int profileId = running->id;
                const quint64 runningRevision = engine->runningRevision();
                const int port = settings.inbound_socks_port;
                const int previousPort = before.inbound_socks_port;
                const quint64 generation = ++reloadGeneration;
                SetReloadRecovery(QStringLiteral("reloading"), previousPort, port);
                QTimer::singleShot(0, engine, [engine, profileId, runningRevision, port, before, next, changed, generation] {
                    if (generation != reloadGeneration) return;
                    const auto current = engine->runningSnapshot();
                    const auto &settings = Configs::dataManager->settingsRepo;
                    if (current != nullptr && current->id == profileId && engine->runningRevision() == runningRevision &&
                        settings->inbound_socks_port == port &&
                        engine->restartPending()) {
                        const quint64 serial = engine->nextStartSerial();
                        auto completion = std::make_shared<QMetaObject::Connection>();
                        *completion = QObject::connect(engine, &EngineControl::startFinished, engine,
                            [engine, completion, serial, profileId, runningRevision, before, next, changed, generation]
                            (quint64 finishedSerial, int finishedProfile, StartOutcome outcome, const QString &error) {
                                if (finishedSerial != serial || finishedProfile != profileId) return;
                                QObject::disconnect(*completion);
                                if (generation != reloadGeneration) return;
                                const int previousPort = before.inbound_socks_port;
                                const int requestedPort = next.inbound_socks_port;
                                if (outcome == StartOutcome::Started) {
                                    SetReloadRecovery(QStringLiteral("applied"), previousPort, requestedPort);
                                    return;
                                }
                                const QString reason = StartFailureReason(outcome);
                                if (outcome == StartOutcome::Superseded || outcome == StartOutcome::Exiting ||
                                    outcome == StartOutcome::Busy) {
                                    SetReloadRecovery(QStringLiteral("superseded"), previousPort, requestedPort, reason);
                                    return;
                                }
                                SetReloadRecovery(QStringLiteral("restoring"), previousPort, requestedPort, reason);
                                const quint64 intentRevision = engine->startIntentRevision();
                                // The start completion is queued before endStart; recover on the next event-loop turn.
                                QTimer::singleShot(0, engine, [engine, profileId, runningRevision, intentRevision,
                                                               before, next, changed, error, reason, generation] {
                                    if (generation != reloadGeneration) return;
                                    if (engine->startIntentRevision() != intentRevision) {
                                        SetReloadRecovery(QStringLiteral("superseded"), before.inbound_socks_port,
                                                          next.inbound_socks_port, reason);
                                        return;
                                    }
                                    auto &settings = *Configs::dataManager->settingsRepo;
                                    // A newer edit or a manual connection change owns the runtime now.
                                    if (settings.prepare_exit) {
                                        SetReloadRecovery(QStringLiteral("superseded"), before.inbound_socks_port, next.inbound_socks_port, reason);
                                        return;
                                    }
                                    for (const auto &name : changed) {
                                        const auto *key = Schema::Find(name);
                                        if (key != nullptr && Schema::Serialize(settings, *key) != Schema::Serialize(next, *key)) {
                                            SetReloadRecovery(QStringLiteral("superseded"), before.inbound_socks_port, next.inbound_socks_port, reason);
                                            return;
                                        }
                                    }
                                    // Build errors happen before the old listener is stopped. Put its saved port back
                                    // without probing or reloading the already working connection.
                                    const auto stillRunning = engine->runningSnapshot();
                                    if (engine->connectionState() == ConnectionState::Running &&
                                        stillRunning != nullptr && stillRunning->id == profileId &&
                                        changed == QStringList{QStringLiteral("inbound_socks_port")}) {
                                        // A manual restart of the same profile can finish before this queued recovery.
                                        // Its profile ID matches, but its listener belongs to a different run.
                                        if (engine->runningRevision() != runningRevision) {
                                            SetReloadRecovery(QStringLiteral("superseded"), before.inbound_socks_port,
                                                              next.inbound_socks_port, reason);
                                            return;
                                        }
                                        Schema::Copy(before, settings, changed);
                                        settings.Save();
                                        EngineEvents::SettingsChanged(changed);
                                        SetReloadRecovery(QStringLiteral("retained"), before.inbound_socks_port, next.inbound_socks_port, reason);
                                        LOG_WARN(QStringLiteral("Connection reload failed (%1); retained the previous running port")
                                            .arg(error));
                                        return;
                                    }
                                    if (engine->connectionState() != ConnectionState::Idle) {
                                        SetReloadRecovery(QStringLiteral("superseded"), before.inbound_socks_port, next.inbound_socks_port, reason);
                                        return;
                                    }
                                    // The failed reload may have stopped the previous run once. Any further run
                                    // transition belongs to a newer start/stop sequence and must not be undone.
                                    if (engine->runningRevision() > runningRevision + 1) {
                                        SetReloadRecovery(QStringLiteral("superseded"), before.inbound_socks_port,
                                                          next.inbound_socks_port, reason);
                                        return;
                                    }
                                    if (auto refused = Apply(before, changed); refused) {
                                        SetReloadRecovery(QStringLiteral("failed"), before.inbound_socks_port, next.inbound_socks_port, reason);
                                        LOG_WARN(QStringLiteral("Could not restore settings after failed connection reload: %1")
                                            .arg(refused->message));
                                        return;
                                    }
                                    LOG_WARN(QStringLiteral("Connection reload failed (%1); restored the previous settings and profile")
                                        .arg(error));
                                    const quint64 retrySerial = engine->nextStartSerial();
                                    auto retry = std::make_shared<QMetaObject::Connection>();
                                    *retry = QObject::connect(engine, &EngineControl::startFinished, engine,
                                        [retry, retrySerial, previousPort = before.inbound_socks_port,
                                         requestedPort = next.inbound_socks_port, reason, generation]
                                        (quint64 finishedSerial, int, StartOutcome retryOutcome, const QString &) {
                                            if (finishedSerial != retrySerial) return;
                                            QObject::disconnect(*retry);
                                            if (generation != reloadGeneration) return;
                                            SetReloadRecovery(retryOutcome == StartOutcome::Started ? QStringLiteral("restored")
                                                                                                 : QStringLiteral("failed"),
                                                              previousPort, requestedPort, reason);
                                        });
                                    engine->start(StartRequest{profileId, false, retrySerial});
                                });
                            });
                        engine->start(StartRequest{profileId, false, serial});
                    } else {
                        SetReloadRecovery(QStringLiteral("superseded"), before.inbound_socks_port, port);
                    }
                });
            }
        }
        LOG_INFO(QStringLiteral("Settings changed: %1").arg(changed.join(QStringLiteral(", "))));
        return std::nullopt;
    }

    std::optional<ServiceError> ApplyEdit(const Configs::SettingsValues &snapshot, const Configs::SettingsValues &proposed,
                                          const ApplyOptions &options, ApplyResult *result) {
        return Apply(proposed, Schema::Diff(snapshot, proposed), options, result);
    }

    std::optional<ServiceError> Update(const std::function<void(Configs::SettingsValues &)> &edit, const ApplyOptions &options,
                                       ApplyResult *result) {
        ENGINE_CHECK_MAIN_THREAD();
        const Configs::SettingsValues &current = *Configs::dataManager->settingsRepo;
        auto proposed = current;
        edit(proposed);
        return Apply(proposed, Schema::Diff(current, proposed), options, result);
    }
} // namespace Engine::SettingsService
