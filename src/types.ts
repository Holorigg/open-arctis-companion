export type DeviceFamily =
  | "Nova5"
  | "GameBuds"
  | "Nova3"
  | "Nova7"
  | "NovaElite"
  | "NovaProOmni";

export type RadioMode = "TwoFourGhz" | "Bluetooth";
export type ChargingStatus = "Unknown" | "Charging" | "NotCharging" | "Discharging";
export type NoiseControlMode = "Off" | "Transparency" | "Anc";
export type BluetoothCallBehavior = "DoNothing" | "AttenuateOtherAudio" | "MuteOtherAudio";
export type WearSenseMode = "ContinuePlaying" | "AutoPause";

export interface EqSlotState {
  name: string;
  is_custom: boolean;
  is_valid: boolean;
  is_applying: boolean;
}

export interface HeadsetState {
  family: DeviceFamily;
  bluetooth_name: string;
  display_name: string;
  bluetooth_address: number;
  connection_state: "Disconnected" | "Connecting" | "Connected" | "Disconnecting";
  is_initialized: boolean;
  init_step_text: string;
  pending_changes: boolean;
  is_saving: boolean;
  last_updated_epoch_ms: number | null;
  serial_number: string;
  dongle_serial_number: string;
  spin_color: string;
  model_id: number;
  platform: string;
  firmware_versions: Record<string, string>;
  battery_level: number | null;
  charging_status: ChargingStatus;
  status_24ghz: number;
  left_bud_battery: number | null;
  right_bud_battery: number | null;
  case_battery: number | null;
  hub_battery: number | null;
  audio_mode: RadioMode;
  eq_sync: boolean;
  eq_24ghz: EqSlotState;
  eq_bt: EqSlotState;
  eq_mic: EqSlotState;
  volume_limiter: boolean;
  extended_range_mode: boolean;
  bt_volume: number;
  vol_24ghz: number;
  chatmix_game: number | null;
  chatmix_chat: number | null;
  onboard_effects: boolean;
  mic_volume: number;
  sidetone_level: number;
  on_ear_sidetone_level: number;
  mic_muted: boolean;
  mic_jack_connected: boolean;
  mute_led_brightness: number;
  mic_nr_boom_enabled: boolean;
  mic_nr_boom_level: number;
  mic_nr_on_ear_enabled: boolean;
  mic_nr_on_ear_level: number;
  noise_control_mode: NoiseControlMode;
  anc_level: number;
  transparency_level: number;
  inactivity_timer_minutes: number;
  bt_power_on_default: boolean;
  bt_call_behavior: BluetoothCallBehavior;
  ble_advertising_enabled: boolean;
  le_audio_connected: boolean;
  wear_sense: WearSenseMode;
}

export interface ButtonLabelsDto {
  leftSingle: string;
  leftDouble: string;
  leftTriple: string;
  leftHold: string;
  rightSingle: string;
  rightDouble: string;
  rightTriple: string;
  rightHold: string;
}

export interface FirmwareStatusDto {
  isUpToDate: boolean;
  targetVersions: Record<string, string>;
  outdatedKeys: string[];
}

export interface HeadsetPayloadDto {
  state: HeadsetState;
  imageStem: string;
  effectiveColor: string;
  buttonLabels: ButtonLabelsDto;
  firmwareStatus: FirmwareStatusDto;
  activeGameProfile: string | null;
}

export type FilterTypeName =
  | "peakingEQ"
  | "lowShelving"
  | "highShelving"
  | "lowPass"
  | "highPass"
  | "notchFilter";

export interface EqFilterDto {
  enabled: boolean;
  qFactor: number;
  frequency: number;
  gain: number;
  type: FilterTypeName;
}

export interface EqFiltersPayloadDto {
  name: string;
  isCustom: boolean;
  filters: EqFilterDto[];
}

export interface GameProfileRule {
  id: string;
  processName: string;
  presetId: string;
  presetName: string;
  enabled: boolean;
}

export interface GameProfilesConfig {
  enabled: boolean;
  targetRadio: "SpeakerBt" | "Speaker24Ghz" | "Both";
  defaultPresetId: string;
  defaultPresetName: string;
  rules: GameProfileRule[];
}

export interface DiscoveredDeviceDto {
  name: string;
  address: string;
  family: DeviceFamily;
  familyLabel: string;
  connected: boolean;
  paired: boolean;
  viaBle: boolean;
  imageStem: string;
}

export interface EqPresetDto {
  id: string;
  name: string;
  isCustom: boolean;
  isFavorite: boolean;
  isSonar: boolean;
  peripheralDevice: number;
}

export interface ConnectedHistoryDto {
  id: string;
  name: string;
  address: string;
  lastSeen: string;
}

export interface AppSettingsDto {
  appVersion: string;
  language: string;
  systemLanguage: string;
  minimizeToTray: boolean;
  analyticsEnabled: boolean;
  bluetoothAvailable: boolean;
  autostartEnabled: boolean;
  lowBatteryAlerts: boolean;
  autoReconnect: boolean;
  autoCheckUpdates: boolean;
}

export interface UpdateCheckResultDto {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  releaseUrl: string;
  releaseNotes: string;
  installFlavor: "windowsNsis" | "windowsPortable";
  assetName: string | null;
  assetUrl: string | null;
  assetSize: number | null;
  checksumUrl: string | null;
}

export interface UpdateProgressDto {
  stage: "checksum" | "downloading" | "verifying" | "installing";
  downloadedBytes: number;
  totalBytes: number | null;
}

export interface FamilyCapabilities {
  hasMicEq: boolean;
  hasChatmix: boolean;
  hasNoiseControl: boolean;
  hasMuteLed: boolean;
  hasExtendedRange: boolean;
  hasEqSync: boolean;
  hasMasterVolumes: boolean;
  hasDualSidetone: boolean;
  hasMicNr: boolean;
  hasOnboardEffects: boolean;
  hasMicMuteToggle: boolean;
  isBuds: boolean;
  showLeAudio: boolean;
  hasBtPowerOptions: boolean;
  hasBtCallOptions: boolean;
  hasWearSense: boolean;
  hasButtonMapping: boolean;
  hasBleAdv: boolean;
  micMin: number;
  micMax: number;
  sidetoneMax: number;
  muteLedMax: number;
  transparencyMax: number;
  inactivityOptions: number[];
}

export function getFamilyCapabilities(family: DeviceFamily): FamilyCapabilities {
  const stdTimer = [0, 1, 5, 10, 15, 30, 45, 60, 75, 90];
  const eliteTimer = [0, 1, 5, 10, 15, 30, 60];
  switch (family) {
    case "Nova7":
      return {
        hasMicEq: true,
        hasChatmix: true,
        hasNoiseControl: false,
        hasMuteLed: true,
        hasExtendedRange: false,
        hasEqSync: false,
        hasMasterVolumes: false,
        hasDualSidetone: false,
        hasMicNr: false,
        hasOnboardEffects: false,
        hasMicMuteToggle: false,
        isBuds: false,
        showLeAudio: false,
        hasBtPowerOptions: true,
        hasBtCallOptions: true,
        hasWearSense: false,
        hasButtonMapping: false,
        hasBleAdv: false,
        micMin: 0,
        micMax: 7,
        sidetoneMax: 3,
        muteLedMax: 3,
        transparencyMax: 3,
        inactivityOptions: stdTimer,
      };
    case "Nova5":
      return {
        hasMicEq: false,
        hasChatmix: false,
        hasNoiseControl: false,
        hasMuteLed: true,
        hasExtendedRange: true,
        hasEqSync: true,
        hasMasterVolumes: false,
        hasDualSidetone: false,
        hasMicNr: false,
        hasOnboardEffects: false,
        hasMicMuteToggle: false,
        isBuds: false,
        showLeAudio: false,
        hasBtPowerOptions: false,
        hasBtCallOptions: false,
        hasWearSense: false,
        hasButtonMapping: false,
        hasBleAdv: false,
        micMin: 0,
        micMax: 15,
        sidetoneMax: 10,
        muteLedMax: 3,
        transparencyMax: 3,
        inactivityOptions: stdTimer,
      };
    case "Nova3":
      return {
        hasMicEq: false,
        hasChatmix: false,
        hasNoiseControl: false,
        hasMuteLed: false,
        hasExtendedRange: true,
        hasEqSync: true,
        hasMasterVolumes: false,
        hasDualSidetone: false,
        hasMicNr: false,
        hasOnboardEffects: false,
        hasMicMuteToggle: false,
        isBuds: false,
        showLeAudio: true,
        hasBtPowerOptions: false,
        hasBtCallOptions: false,
        hasWearSense: false,
        hasButtonMapping: false,
        hasBleAdv: true,
        micMin: 0,
        micMax: 15,
        sidetoneMax: 10,
        muteLedMax: 3,
        transparencyMax: 3,
        inactivityOptions: stdTimer,
      };
    case "GameBuds":
      return {
        hasMicEq: false,
        hasChatmix: false,
        hasNoiseControl: true,
        hasMuteLed: false,
        hasExtendedRange: false,
        hasEqSync: true,
        hasMasterVolumes: true,
        hasDualSidetone: false,
        hasMicNr: false,
        hasOnboardEffects: true,
        hasMicMuteToggle: true,
        isBuds: true,
        showLeAudio: false,
        hasBtPowerOptions: false,
        hasBtCallOptions: false,
        hasWearSense: true,
        hasButtonMapping: true,
        hasBleAdv: false,
        micMin: 1,
        micMax: 10,
        sidetoneMax: 3,
        muteLedMax: 3,
        transparencyMax: 3,
        inactivityOptions: stdTimer,
      };
    case "NovaElite":
      return {
        hasMicEq: true,
        hasChatmix: false,
        hasNoiseControl: true,
        hasMuteLed: true,
        hasExtendedRange: false,
        hasEqSync: false,
        hasMasterVolumes: false,
        hasDualSidetone: true,
        hasMicNr: true,
        hasOnboardEffects: false,
        hasMicMuteToggle: false,
        isBuds: false,
        showLeAudio: false,
        hasBtPowerOptions: true,
        hasBtCallOptions: true,
        hasWearSense: false,
        hasButtonMapping: false,
        hasBleAdv: false,
        micMin: 1,
        micMax: 10,
        sidetoneMax: 10,
        muteLedMax: 10,
        transparencyMax: 10,
        inactivityOptions: eliteTimer,
      };
    case "NovaProOmni":
      return {
        hasMicEq: true,
        hasChatmix: false,
        hasNoiseControl: true,
        hasMuteLed: true,
        hasExtendedRange: false,
        hasEqSync: false,
        hasMasterVolumes: false,
        hasDualSidetone: false,
        hasMicNr: true,
        hasOnboardEffects: false,
        hasMicMuteToggle: false,
        isBuds: false,
        showLeAudio: false,
        hasBtPowerOptions: true,
        hasBtCallOptions: true,
        hasWearSense: false,
        hasButtonMapping: false,
        hasBleAdv: false,
        micMin: 1,
        micMax: 10,
        sidetoneMax: 10,
        muteLedMax: 10,
        transparencyMax: 10,
        inactivityOptions: eliteTimer,
      };
  }
}
