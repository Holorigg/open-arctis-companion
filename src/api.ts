import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppSettingsDto,
  ConnectedHistoryDto,
  DiscoveredDeviceDto,
  EqFilterDto,
  EqFiltersPayloadDto,
  EqPresetDto,
  GameProfilesConfig,
  HeadsetPayloadDto,
  UpdateCheckResultDto,
  UpdateProgressDto,
} from "./types";

export const api = {
  getAppSettings: () => invoke<AppSettingsDto>("get_app_settings"),
  setAppSetting: (key: string, value: string) =>
    invoke<void>("set_app_setting", { key, value }),
  scanDevices: (includeBle: boolean) =>
    invoke<DiscoveredDeviceDto[]>("scan_devices", { includeBle }),
  connectDevice: (address: string, name: string) =>
    invoke<HeadsetPayloadDto>("connect_device", { address, name }),
  disconnectDevice: () => invoke<void>("disconnect_device"),
  getCurrentHeadset: () => invoke<HeadsetPayloadDto | null>("get_current_headset"),
  sendCommand: (cmd: Record<string, unknown>) =>
    invoke<void>("send_device_command", { cmd }),
  listEqPresets: (peripheral: string, query: string) =>
    invoke<EqPresetDto[]>("list_eq_presets", { peripheral, query }),
  toggleFavoritePreset: (id: string, favorite: boolean) =>
    invoke<void>("toggle_favorite_preset", { id, favorite }),
  deleteCustomPreset: (id: string) =>
    invoke<boolean>("delete_custom_preset", { id }),
  getPresetFilters: (peripheral: string, presetId: string) =>
    invoke<EqFiltersPayloadDto>("get_preset_filters", { peripheral, presetId }),
  getCurrentEqFilters: (peripheral: string) =>
    invoke<EqFiltersPayloadDto>("get_current_eq_filters", { peripheral }),
  applyCustomFilters: (peripheral: string, name: string, filters: EqFilterDto[]) =>
    invoke<void>("apply_custom_filters", { peripheral, name, filters }),
  saveCustomPreset: (peripheral: string, name: string, filters: EqFilterDto[]) =>
    invoke<EqPresetDto>("save_custom_preset", { peripheral, name, filters }),
  exportPresetJson: (peripheral: string, name: string, filters: EqFilterDto[]) =>
    invoke<string>("export_preset_json", { peripheral, name, filters }),
  parseImportedPresetJson: (jsonStr: string) =>
    invoke<EqFiltersPayloadDto>("parse_imported_preset_json", { jsonStr }),
  getGameProfiles: () => invoke<GameProfilesConfig>("get_game_profiles"),
  saveGameProfiles: (config: GameProfilesConfig) =>
    invoke<void>("save_game_profiles", { config }),
  listRunningProcesses: () => invoke<string[]>("list_running_processes"),
  setAppearanceColor: (color: string) =>
    invoke<void>("set_appearance_color", { color }),
  listConnectedHistory: () =>
    invoke<ConnectedHistoryDto[]>("list_connected_history"),
  forgetConnectedHistory: (id: string) =>
    invoke<void>("forget_connected_history", { id }),
  openExternalUrl: (url: string) =>
    invoke<void>("open_external_url", { url }),
  checkForUpdates: () => invoke<UpdateCheckResultDto>("check_for_updates"),
  getPendingUpdate: () => invoke<UpdateCheckResultDto | null>("get_pending_update"),
  installPendingUpdate: () => invoke<void>("install_pending_update"),
  onHeadsetState: (cb: (payload: HeadsetPayloadDto) => void): Promise<UnlistenFn> =>
    listen<HeadsetPayloadDto>("headset-state", (e) => cb(e.payload)),
  onUpdateAvailable: (
    cb: (info: UpdateCheckResultDto) => void
  ): Promise<UnlistenFn> =>
    listen<UpdateCheckResultDto>("update-available", (e) => cb(e.payload)),
  onUpdateProgress: (
    cb: (prog: UpdateProgressDto) => void
  ): Promise<UnlistenFn> =>
    listen<UpdateProgressDto>("update-progress", (e) => cb(e.payload)),
};
