import React, { useCallback, useEffect, useState } from "react";
import { api } from "./api";
import { resolveLang, t, type Lang } from "./i18n";
import {
  getFamilyCapabilities,
  type AppSettingsDto,
  type DiscoveredDeviceDto,
  type EqPresetDto,
  type HeadsetPayloadDto,
  type UpdateCheckResultDto,
  type UpdateProgressDto,
} from "./types";
import { TitleBar } from "./components/TitleBar";
import { DeviceSidebar, type NavTab } from "./components/DeviceSidebar";
import { AudioTab } from "./components/AudioTab";
import { MicTab } from "./components/MicTab";
import { EqBrowser, type EqPeripheralKey } from "./components/EqBrowser";
import { EqEditor } from "./components/EqEditor";
import { GameProfilesView } from "./components/GameProfilesView";
import { SettingsView } from "./components/SettingsView";
import { DiscoveryView } from "./components/DiscoveryView";

export default function App() {
  const [appSettings, setAppSettings] = useState<AppSettingsDto>({
    appVersion: "1.0.1",
    language: "auto",
    systemLanguage: "en",
    minimizeToTray: true,
    analyticsEnabled: true,
    bluetoothAvailable: true,
    autostartEnabled: false,
    lowBatteryAlerts: true,
    autoReconnect: true,
    autoCheckUpdates: true,
  });
  const [pendingUpdate, setPendingUpdate] = useState<UpdateCheckResultDto | null>(null);
  const [updateDismissed, setUpdateDismissed] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<UpdateProgressDto | null>(null);
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const [devices, setDevices] = useState<DiscoveredDeviceDto[]>([]);
  const [scanning, setScanning] = useState(false);
  const [connectingAddr, setConnectingAddr] = useState<string | null>(null);
  const [headset, setHeadset] = useState<HeadsetPayloadDto | null>(null);
  const [showDiscovery, setShowDiscovery] = useState(true);
  const [standaloneSettings, setStandaloneSettings] = useState(false);
  const [activeTab, setActiveTab] = useState<NavTab>("audio");
  const [eqPeripheral, setEqPeripheral] = useState<EqPeripheralKey>("SpeakerBt");
  const [editorPresetId, setEditorPresetId] = useState<string | null>(null);
  const [toast, setToast] = useState<{ msg: string; isErr: boolean } | null>(null);

  const lang: Lang = resolveLang(appSettings.language, appSettings.systemLanguage);

  const showToast = useCallback((msg: string, isErr = false) => {
    setToast({ msg, isErr });
  }, []);

  useEffect(() => {
    if (!toast) return;
    const id = window.setTimeout(() => setToast(null), 3200);
    return () => window.clearTimeout(id);
  }, [toast]);

  // Subscribe to live Rust headset state & updater notifications
  useEffect(() => {
    let unlistenState: (() => void) | null = null;
    let unlistenUpd: (() => void) | null = null;
    let unlistenProg: (() => void) | null = null;
    api.onHeadsetState((payload) => {
      setHeadset(payload);
    }).then((fn) => {
      unlistenState = fn;
    });
    api.onUpdateAvailable((info) => {
      setPendingUpdate(info);
      setUpdateDismissed(false);
    }).then((fn) => {
      unlistenUpd = fn;
    });
    api.onUpdateProgress((prog) => {
      setUpdateProgress(prog);
    }).then((fn) => {
      unlistenProg = fn;
    });
    api.getPendingUpdate().then((cached) => {
      if (cached && cached.updateAvailable) {
        setPendingUpdate(cached);
      }
    });
    return () => {
      if (unlistenState) unlistenState();
      if (unlistenUpd) unlistenUpd();
      if (unlistenProg) unlistenProg();
    };
  }, []);

  const handleCheckUpdates = useCallback(async () => {
    if (checkingUpdates) return;
    setCheckingUpdates(true);
    try {
      const res = await api.checkForUpdates();
      if (res.updateAvailable) {
        setPendingUpdate(res);
        setUpdateDismissed(false);
        showToast(`${t(lang, "updateAvailableTitle")}: v${res.latestVersion}`);
      } else {
        setPendingUpdate(null);
        showToast(`${t(lang, "appUpToDate")} (v${res.currentVersion})`);
      }
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setCheckingUpdates(false);
    }
  }, [checkingUpdates, lang, showToast]);

  const handleInstallUpdate = useCallback(async () => {
    if (updateProgress) return;
    setUpdateProgress({ stage: "checksum", downloadedBytes: 0, totalBytes: null });
    try {
      await api.installPendingUpdate();
    } catch (e) {
      setUpdateProgress(null);
      showToast(String(e), true);
    }
  }, [updateProgress, showToast]);

  const connectTarget = useCallback(
    async (dev: DiscoveredDeviceDto) => {
      setConnectingAddr(dev.address);
      try {
        const payload = await api.connectDevice(dev.address, dev.name);
        setHeadset(payload);
        setShowDiscovery(false);
        setStandaloneSettings(false);
        setActiveTab("audio");
      } catch (e) {
        showToast(String(e), true);
      } finally {
        setConnectingAddr(null);
      }
    },
    [showToast]
  );

  // Startup: load settings, scan paired devices, auto-connect to active headset!
  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const cfg = await api.getAppSettings();
        if (!cancelled) setAppSettings(cfg);

        const existing = await api.getCurrentHeadset();
        if (existing && !cancelled) {
          setHeadset(existing);
          setShowDiscovery(false);
          return;
        }

        const paired = await api.scanDevices(false);
        if (cancelled) return;
        setDevices(paired);

        const active = paired.find((d) => d.connected);
        if (active) {
          await connectTarget(active);
        }
      } catch (e) {
        if (!cancelled) showToast(String(e), true);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [connectTarget, showToast]);

  const handleScan = async () => {
    setScanning(true);
    try {
      const list = await api.scanDevices(true);
      setDevices(list);
    } catch (e) {
      showToast(String(e), true);
    } finally {
      setScanning(false);
    }
  };

  const handleCommand = async (cmd: Record<string, unknown>) => {
    try {
      await api.sendCommand(cmd);
    } catch (e) {
      showToast(String(e), true);
    }
  };

  const handleApplyEq = async (peripheral: EqPeripheralKey, preset: EqPresetDto) => {
    await api.sendCommand({
      type: "setEqPreset",
      peripheral,
      preset_id: preset.id,
    });
  };

  const handleChangeAppSetting = async (key: string, value: string) => {
    await api.setAppSetting(key, value);
    const updated = await api.getAppSettings();
    setAppSettings(updated);
  };

  const caps = headset ? getFamilyCapabilities(headset.state.family) : null;

  const updateProgressLabel = updateProgress
    ? updateProgress.stage === "checksum"
      ? t(lang, "updStageChecksum")
      : updateProgress.stage === "verifying"
      ? t(lang, "updStageVerifying")
      : updateProgress.stage === "installing"
      ? t(lang, "updStageInstalling")
      : `${t(lang, "updStageDownloading")}${
          updateProgress.totalBytes
            ? ` (${Math.min(
                100,
                Math.round((updateProgress.downloadedBytes / updateProgress.totalBytes) * 100)
              )}%)`
            : ""
        }`
    : null;

  return (
    <div className="app-root">
      <TitleBar lang={lang} deviceName={headset?.state.display_name} />

      {pendingUpdate && pendingUpdate.updateAvailable && !updateDismissed && (
        <div className="update-banner">
          <div className="update-banner-left">
            <span className="pill pill-orange">v{pendingUpdate.latestVersion}</span>
            <span className="update-banner-text">
              {updateProgressLabel ??
                `${t(lang, "updateAvailableTitle")}: v${pendingUpdate.currentVersion} → v${pendingUpdate.latestVersion}`}
            </span>
          </div>
          <div className="update-banner-actions">
            <button
              type="button"
              className="btn btn-primary btn-sm"
              disabled={updateProgress !== null}
              onClick={handleInstallUpdate}
            >
              {updateProgress ? "..." : t(lang, "installUpdateBtn")}
            </button>
            <button
              type="button"
              className="btn btn-secondary btn-sm"
              onClick={() => api.openExternalUrl(pendingUpdate.releaseUrl)}
            >
              {t(lang, "releaseNotesBtn")}
            </button>
            {!updateProgress && (
              <button
                type="button"
                className="icon-btn"
                style={{ width: 26, height: 26 }}
                onClick={() => setUpdateDismissed(true)}
              >
                ✕
              </button>
            )}
          </div>
        </div>
      )}

      {showDiscovery || !headset || !caps ? (
        standaloneSettings ? (
          <div className="workspace">
            <div className="discovery-wrap">
              <div>
                <button
                  type="button"
                  className="btn btn-secondary btn-sm"
                  onClick={() => setStandaloneSettings(false)}
                >
                  ← {t(lang, "backToDevices")}
                </button>
              </div>
              <SettingsView
                lang={lang}
                payload={null}
                caps={null}
                appSettings={appSettings}
                pendingUpdate={pendingUpdate}
                checkingUpdates={checkingUpdates}
                updating={updateProgress !== null}
                onCheckUpdates={handleCheckUpdates}
                onInstallUpdate={handleInstallUpdate}
                onCommand={handleCommand}
                onChangeAppSetting={handleChangeAppSetting}
                onToast={showToast}
              />
            </div>
          </div>
        ) : (
          <DiscoveryView
            lang={lang}
            btAvailable={appSettings.bluetoothAvailable}
            devices={devices}
            scanning={scanning}
            connectingAddr={connectingAddr}
            onScan={handleScan}
            onConnect={connectTarget}
            onOpenSettings={() => setStandaloneSettings(true)}
          />
        )
      ) : (
        <div className="shell">
          <DeviceSidebar
            lang={lang}
            payload={headset}
            caps={caps}
            activeTab={activeTab}
            onSelectTab={setActiveTab}
            onRefresh={() => handleCommand({ type: "refreshState" })}
            onSwitchDevice={() => {
              setShowDiscovery(true);
              handleScan();
            }}
          />

          <main className="workspace">
            {activeTab === "audio" && (
              <AudioTab
                lang={lang}
                state={headset.state}
                caps={caps}
                onCommand={handleCommand}
                onOpenEq={(p) => {
                  setEqPeripheral(p);
                  setActiveTab("eq");
                }}
              />
            )}

            {activeTab === "mic" && (
              <MicTab
                lang={lang}
                state={headset.state}
                caps={caps}
                onCommand={handleCommand}
                onOpenMicEq={() => {
                  setEqPeripheral("Mic");
                  setActiveTab("eq");
                }}
              />
            )}

            {activeTab === "eq" && (
              <EqBrowser
                lang={lang}
                state={headset.state}
                caps={caps}
                peripheral={eqPeripheral}
                onChangePeripheral={setEqPeripheral}
                onApplyPreset={handleApplyEq}
                onEditPreset={(p, presetId) => {
                  setEqPeripheral(p);
                  setEditorPresetId(presetId);
                  setActiveTab("eqEditor");
                }}
                onToast={showToast}
              />
            )}

            {activeTab === "eqEditor" && (
              <EqEditor
                lang={lang}
                caps={caps}
                peripheral={eqPeripheral}
                initialPresetId={editorPresetId}
                onChangePeripheral={(p) => {
                  setEqPeripheral(p);
                  setEditorPresetId(null);
                }}
                onToast={showToast}
              />
            )}

            {activeTab === "gameProfiles" && (
              <GameProfilesView
                lang={lang}
                activeGameProfile={headset.activeGameProfile}
                onToast={showToast}
              />
            )}

            {activeTab === "settings" && (
              <SettingsView
                lang={lang}
                payload={headset}
                caps={caps}
                appSettings={appSettings}
                pendingUpdate={pendingUpdate}
                checkingUpdates={checkingUpdates}
                updating={updateProgress !== null}
                onCheckUpdates={handleCheckUpdates}
                onInstallUpdate={handleInstallUpdate}
                onCommand={handleCommand}
                onChangeAppSetting={handleChangeAppSetting}
                onToast={showToast}
              />
            )}
          </main>
        </div>
      )}

      {toast && (
        <div className={`toast-bar ${toast.isErr ? "err" : "ok"}`}>
          <span>{toast.msg}</span>
        </div>
      )}
    </div>
  );
}
